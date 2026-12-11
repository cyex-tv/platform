// Mock API: upload standing settings (ADR 0070; apps/api/src/standing.rs). As the API:
// standingSettings and standingSettingsDefaults are public, `updatedBy` only for staff (the mock's
// ADMIN), and setStandingSettings needs ADMIN, checks every number against the same ranges
// (bad_standing_settings, naming the field) and keeps them until the mock restarts.
import { ME_SUMMARY } from './config.mjs';
// The API's error shape (as sets.mjs), here so this file imports nothing that imports it back.
const err = (message, code) => ({ data: null, errors: [{ message, extensions: { code } }] });

export const STANDING_DEFAULTS = Object.freeze({
  threshold: 100, floor: -50, decayFloor: 0, deniedPenalty: 3, removedPenalty: 10, decayPoints: 10, decayDays: 30,
  importedPoints: 1, step1Points: 1, step1UpTo: 10, step2Points: 2, step2UpTo: 20, step3Points: 3, seasonalMinPoints: 0,
});
const KEYS = Object.keys(STANDING_DEFAULTS);

/** The live numbers (the karma answers read threshold and floor from here). */
export const STANDING = { ...STANDING_DEFAULTS };
let updatedAt = '2027-02-03T00:00:00.000Z';
let updatedBy = null;

// The API's order and words (standing::check).
const RANGES = [
  ['threshold', 'Instant approval', () => [1, 10000]],
  ['floor', 'Floor', () => [-1000, 0]],
  ['decayFloor', 'Decay floor', (i) => [i.floor, i.threshold - 1]],
  ['seasonalMinPoints', 'Seasonal minimum', (i) => [i.floor, i.threshold]],
  ['step1Points', 'Step 1 points', () => [0, 100]],
  ['step1UpTo', 'Step 1 streak', () => [1, 9999]],
  ['step2Points', 'Step 2 points', () => [0, 100]],
  ['step2UpTo', 'Step 2 streak', (i) => [i.step1UpTo + 1, 10000]],
  ['step3Points', 'Step 3 points', () => [0, 100]],
  ['importedPoints', 'Imported points', () => [0, 100]],
  ['deniedPenalty', 'Denied penalty', () => [0, 1000]],
  ['removedPenalty', 'Removed penalty', (i) => [i.deniedPenalty, 1000]],
  ['decayPoints', 'Decay points', () => [0, 1000]],
  ['decayDays', 'Decay days', () => [1, 365]],
];
const num = (n) => (n < 0 ? '-' : '') + String(Math.abs(n)).replace(/\B(?=(\d{3})+(?!\d))/g, '.');

/** The first number out of range, as the API words it, or null. */
export function standingProblem(input) {
  for (const k of KEYS) if (!Number.isInteger(input?.[k])) return `${k} must be a whole number.`;
  for (const [k, label, range] of RANGES) {
    const [min, max] = range(input);
    if (input[k] < min || input[k] > max) return `${label} must be between ${num(min)} and ${num(max)}.`;
  }
  return null;
}

const out = (admin) => ({ ...STANDING, updatedAt, updatedBy: admin && updatedBy ? { ...updatedBy } : null });

export function standingAnswer(q, v, session, admin) {
  const field = (name) => new RegExp(`\\b${name}\\b`).test(q);
  const data = {};
  if (field('standingSettings')) data.standingSettings = out(session && admin);
  if (field('standingSettingsDefaults')) data.standingSettingsDefaults = { ...STANDING_DEFAULTS, updatedAt: null, updatedBy: null };
  if (field('setStandingSettings')) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    if (!admin) return err('Requires standing.settings.', 'forbidden');
    const problem = standingProblem(v.input);
    if (problem) return err(problem, 'bad_standing_settings');
    if (KEYS.some((k) => STANDING[k] !== v.input[k])) {
      for (const k of KEYS) STANDING[k] = v.input[k];
      updatedAt = new Date().toISOString();
      updatedBy = { id: ME_SUMMARY.id, displayName: ME_SUMMARY.displayName };
    }
    data.setStandingSettings = out(true);
  }
  return Object.keys(data).length ? { data } : null;
}
