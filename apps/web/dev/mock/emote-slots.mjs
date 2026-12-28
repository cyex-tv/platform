// Mock API: emote slot settings (ADR 0103; apps/api/src/emote_slots.rs). As the API: the numbers are
// public, `updatedBy` and the preview are for staff (the mock's ADMIN), and a change is checked
// against the same ranges (bad_emote_slot_settings) and kept until the mock restarts. The counts are
// made up; `me.setSlots` follows the numbers (./subscription.mjs).
import { ME_SUMMARY } from './config.mjs';
const err = (message, code) => ({ data: null, errors: [{ message, extensions: { code } }] });
const num = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, '.');

export const SLOTS = { base: 1000, step: 50, max: 2500 };
let updatedAt = '2027-03-11T00:00:00.000Z';
let updatedBy = null;

export function slotsProblem(i) {
  const checks = [['base', 'Starting slots', 100, 10_000], ['step', 'Slots per month', 1, 1000], ['max', 'The most', i?.base, 10_000]];
  for (const [k, label, min, max] of checks) if (!Number.isInteger(i?.[k]) || i[k] < min || i[k] > max) return `${label} must be between ${num(min)} and ${num(max)}.`;
  return null;
}
const effect = (i) => {
  const base = i.base > SLOTS.base;
  const subs = i.base + i.step > SLOTS.base + SLOTS.step || i.max > SLOTS.max;
  return { accounts: base ? 12_480 : subs ? 212 : 0, sets: base ? 13_902 : subs ? 240 : 0, kept: base ? 37 : subs ? 4 : 0 };
};
const out = (admin) => ({ ...SLOTS, updatedAt, updatedBy: admin && updatedBy ? { ...updatedBy } : null });

export function emoteSlotsAnswer(q, v, session, admin) {
  const field = (name) => new RegExp(`\\b${name}\\b`).test(q);
  const data = {};
  if (field('emoteSlotSettings')) data.emoteSlotSettings = out(session && admin);
  for (const name of ['emoteSlotPreview', 'setEmoteSlotSettings']) {
    if (!field(name)) continue;
    if (!session) return err('Sign in to use this.', 'signed_out');
    if (!admin) return err('Requires slots.manage.', 'forbidden');
    const problem = slotsProblem(v.input);
    if (problem) return err(problem, 'bad_emote_slot_settings');
    const e = effect(v.input);
    if (name === 'emoteSlotPreview') data[name] = e;
    else {
      Object.assign(SLOTS, { base: v.input.base, step: v.input.step, max: v.input.max });
      updatedAt = new Date().toISOString();
      updatedBy = { id: ME_SUMMARY.id, displayName: ME_SUMMARY.displayName };
      data[name] = { settings: out(true), accounts: e.accounts, sets: e.sets };
    }
  }
  return Object.keys(data).length ? { data } : null;
}
