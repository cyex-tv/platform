// Mock API: messages staff write to accounts and what shows of restrictions (ADR 0123;
// apps/api/src/staff_messages.rs). Kept until the mock restarts.
//   MOCK_RESTRICTED=1  the signed-in account has running restrictions
//   MOCK_MESSAGES=1    the signed-in account has open messages: a warning pop-up and banner, and a named note
import { ME_ID, ME_SUMMARY, OTHERS } from './config.mjs';
import { NOTES } from './account.mjs';

const err = (message, code) => ({ data: null, errors: [{ message, extensions: { code } }] });
const signedOut = () => err('Sign in to use this.', 'signed_out');
const people = new Map([ME_SUMMARY, ...OTHERS].map((a) => [a.id, a]));
const person = (a) => ({ id: a.id, displayName: a.displayName, avatar: a.avatar ?? null });
const hours = (n) => new Date(Date.now() + n * 3_600_000).toISOString();

/** Restrictions anyone may see: one that ends, one that doesn't, and a whole account. */
export const WHOLE_RESTRICTED = OTHERS[OTHERS.length - 1].id;
const PUBLIC = new Map([
  [OTHERS[3].id, { wholeAccount: false, temporary: true }],
  [OTHERS[4].id, { wholeAccount: false, temporary: false }],
  [WHOLE_RESTRICTED, { wholeAccount: true, temporary: true }],
]);
const MINE = process.env.MOCK_RESTRICTED === '1'
  ? [{ kind: 'UPLOADS', endsAt: hours(53.4) }, { kind: 'TICKETS', endsAt: null }, { kind: 'AVATARS', endsAt: hours(0.02) }]
  : [];

let next = 1;
const MESSAGES = [];
function add({ tone, types, title, text, showSender, accountIds, by = ME_SUMMARY, at = new Date().toISOString() }) {
  const m = {
    id: `01JD8XMSG${String(next++).padStart(17, '0')}`, tone, types: [...new Set(types)], title: title.trim(), text: text.trim(), showSender, by, createdAt: at, withdrawnAt: null,
    to: [...new Set(accountIds)].map((id) => ({ id, closed: new Set(), seenAt: null })),
  };
  MESSAGES.unshift(m);
  return m;
}
add({ tone: 'INFO', types: ['INBOX'], title: 'Thanks for the reports', text: 'Your three bug reports are fixed now.', showSender: true, accountIds: [OTHERS[0].id], at: hours(-400) }).to[0].seenAt = hours(-390);
const old = add({ tone: 'WARNING', types: ['POPUP', 'INBOX'], title: 'Please stop uploading other people’s emotes', text: 'Several of your uploads were copies of emotes other people made.\n\nThe next one will pause your uploads.', showSender: false, accountIds: [OTHERS[1].id, OTHERS[2].id, OTHERS[3].id], by: OTHERS[0], at: hours(-50) });
old.to[0].seenAt = hours(-48);
if (process.env.MOCK_MESSAGES === '1') {
  add({ tone: 'INFO', types: ['BANNER'], title: 'Your badge was approved and shows in chat now', text: 'It can take a minute until everyone sees it.', showSender: true, accountIds: [ME_ID], by: OTHERS[0], at: hours(-3) });
  add({ tone: 'WARNING', types: ['BANNER', 'POPUP', 'INBOX'], title: 'Please change your profile picture', text: 'Your profile picture breaks the rules on adult content.\n\nPlease pick another one within 24 hours. Otherwise we remove it.', showSender: false, accountIds: [ME_ID], by: OTHERS[1], at: hours(-1) });
}

const open = (m, to) => ['BANNER', 'POPUP'].filter((t) => m.types.includes(t) && !to.closed.has(t));
const sent = (m) => ({
  id: m.id, tone: m.tone, types: m.types, title: m.title, text: m.text, showSender: m.showSender, sentBy: person(m.by),
  createdAt: m.createdAt, withdrawnAt: m.withdrawnAt, recipientCount: m.to.length, seenCount: m.to.filter((t) => t.seenAt).length,
});

export function messageProblem(i) {
  const ids = i?.accountIds ?? [];
  if (!ids.length || ids.length > 100 || ids.some((id) => !people.has(id))) return ['Choose 1 to 100 accounts that exist to send this to.', 'bad_recipients'];
  if (!i.types?.length) return ['Choose at least one place to show it.', 'bad_types'];
  const title = i.title?.trim() ?? '';
  if (!title || [...title].length > 80 || title.includes('\n')) return ['Titles are one line of 1 to 80 characters.', 'bad_title'];
  const text = i.text?.trim() ?? '';
  if (!text || [...text].length > 1000) return ['Messages must be 1 to 1000 characters long.', 'bad_text'];
  return null;
}

export function staffMessagesAnswer(q, v, session, admin) {
  const field = (name) => new RegExp(`\\b${name}\\b`).test(q);
  const data = {};
  if (field('publicRestriction')) data.publicRestriction = PUBLIC.get(v.accountId) ?? null;
  for (const name of ['myRestrictions', 'myStaffMessages', 'closeStaffMessage']) if (field(name) && !session) return signedOut();
  if (field('myRestrictions')) data.myRestrictions = MINE.filter((r) => !r.endsAt || Date.parse(r.endsAt) > Date.now());
  if (field('myStaffMessages')) {
    data.myStaffMessages = MESSAGES.filter((m) => !m.withdrawnAt).flatMap((m) => {
      const to = m.to.find((t) => t.id === ME_ID);
      const places = to ? open(m, to) : [];
      return places.length ? [{ id: m.id, tone: m.tone, title: m.title, text: m.text, senderName: m.showSender ? m.by.displayName : null, open: places, createdAt: m.createdAt }] : [];
    }).slice(0, 10);
  }
  if (field('closeStaffMessage')) {
    const to = MESSAGES.find((m) => m.id === v.id)?.to.find((t) => t.id === ME_ID);
    if (!to) return err('Not found.', 'not_found');
    if (!['BANNER', 'POPUP'].includes(v.place)) return err('Only a banner or a pop-up can be closed.', 'bad_types');
    to.closed.add(v.place);
    to.seenAt ??= new Date().toISOString();
    data.closeStaffMessage = true;
  }
  const staff = ['staffMessages', 'staffMessageRecipients', 'sendStaffMessage', 'withdrawStaffMessage'].filter(field);
  if (staff.length && !session) return signedOut();
  if (staff.length && !admin) return err('Requires users.message.', 'forbidden');
  if (field('staffMessages')) {
    const list = MESSAGES.filter((m) => !v.accountId || m.to.some((t) => t.id === v.accountId));
    const from = v.before ? list.findIndex((m) => m.id === v.before) + 1 : 0;
    data.staffMessages = list.slice(from, from + 50).map(sent);
  }
  if (field('staffMessageRecipients')) {
    data.staffMessageRecipients = (MESSAGES.find((m) => m.id === v.id)?.to ?? []).map((t) => ({ account: person(people.get(t.id)), seenAt: t.seenAt }));
  }
  if (field('sendStaffMessage')) {
    const problem = messageProblem(v.input);
    if (problem) return err(...problem);
    const m = add(v.input);
    if (m.types.includes('INBOX') && m.to.some((t) => t.id === ME_ID)) {
      NOTES.unshift({ id: m.id, kind: 'staff.message', payload: JSON.stringify({ title: m.title, text: m.text, tone: m.tone.toLowerCase(), ...(m.showSender ? { from_id: ME_ID, from_name: ME_SUMMARY.displayName } : {}) }), createdAt: m.createdAt, read: false });
    }
    data.sendStaffMessage = sent(m);
  }
  if (field('withdrawStaffMessage')) {
    const m = MESSAGES.find((x) => x.id === v.id);
    if (!m) return err('Not found.', 'not_found');
    data.withdrawStaffMessage = !m.withdrawnAt;
    m.withdrawnAt ??= new Date().toISOString();
    const note = NOTES.findIndex((n) => n.id === m.id);
    if (note >= 0) NOTES.splice(note, 1);
  }
  return Object.keys(data).length ? { data } : null;
}
