// What is wrong with the code creator's form, field by field (null = fine). Pure, so it is tested.
import { customProblem, daysProblem, prefixProblem } from '$lib/admin/shop-codes';
import { num, opt } from './creator';

export type CreatorForm = {
  own: boolean;
  custom: string;
  prefixOn: boolean;
  prefix: string;
  length: number;
  amount: string;
  rows: string[];
  days: string;
  daysValue: number | null;
  skipNow: boolean;
  itemId: string;
  badgeIds: string[];
  paintIds: string[];
  eventIds: string[];
  checkout: boolean;
  priceId: string;
  startsOn: boolean;
  starts: string;
  expiresOn: boolean;
  expires: string;
  uses: string;
  maxOn: boolean;
  maxUses: string;
  perOn: boolean;
  perAccount: string;
  name: string;
  note: string;
};

const inRange = (v: number | null, lo: number, hi: number) => v === null || (v >= lo && v <= hi);

export function creatorProblems(f: CreatorForm, clock: number) {
  const { own, custom, prefixOn, prefix, length, amount, rows, days, daysValue, skipNow, itemId, badgeIds, paintIds, eventIds, checkout, priceId, startsOn, starts, expiresOn, expires, uses, maxOn, maxUses, perOn, perAccount, name, note } = f;
  return {
    own: own ? customProblem(custom) : null,
    prefix: !own && prefixOn ? (prefix.trim() ? prefixProblem(prefix, length) : 'Type a prefix, or untick it.') : null,
    amount: !own && !(num(amount) >= 1 && num(amount) <= 1000) ? 'Enter between 1 and 1.000 codes.' : null,
    days: rows.includes('days') ? (days.trim() ? daysProblem(daysValue, skipNow) : 'Enter the days, or remove the row.') : null,
    item: rows.includes('item') && !itemId ? 'Pick a shop item, or remove the row.' : null,
    cosmetics: rows.includes('cosmetics') && badgeIds.length + paintIds.length === 0 ? 'Pick a badge or paint, or remove the row.' : null,
    events: rows.includes('events') && !eventIds.length ? 'Pick an event, or remove the row.' : null,
    gives: !rows.length ? 'Add what the code gives.' : null,
    price: checkout && !/^pri_[a-z0-9]{1,64}$/.test(priceId.trim()) ? 'Enter the checkout price ID, like pri_01h…' : null,
    starts: startsOn ? (!starts ? 'Pick a start, or untick it.' : Date.parse(starts) < clock - 60_000 ? 'Choose a time from now on.' : null) : null,
    expires: expiresOn
      ? !expires
        ? 'Pick an expiry, or untick it.'
        : Date.parse(expires) <= clock || (startsOn && starts && Date.parse(expires) <= Date.parse(starts))
          ? 'Choose a time in the future and after the start.'
          : null
      : null,
    uses: !(num(uses) >= 1 && num(uses) <= 1_000_000) ? 'Enter between 1 and 1.000.000 uses.' : null,
    maxUses: maxOn && (!maxUses.trim() || Number.isNaN(opt(maxUses)) || !inRange(opt(maxUses), 1, 1_000_000)) ? 'Enter 1 to 1.000.000, or untick it.' : null,
    perAccount: perOn && (!perAccount.trim() || Number.isNaN(opt(perAccount)) || !inRange(opt(perAccount), 1, 1000)) ? 'Enter 1 to 1.000, or untick it.' : null,
    name: !name.trim() || name.trim().length > 64 ? 'Enter a name (1 to 64 characters).' : null,
    note: note.trim().length > 500 ? 'Keep the note to 500 characters.' : null,
  };
}

export type CreatorProblems = ReturnType<typeof creatorProblems>;

// Where each mistake is shown, so the first one in the dialog's order (not the order of the
// checks above) gets focus, also for the ones that carry no aria-invalid of their own.
export const FIELD_OF: Record<keyof CreatorProblems, string> = {
  own: '#cc-own-code',
  prefix: '#cc-prefix',
  amount: '#cc-amount',
  days: '#cc-days',
  item: '#cc-item',
  cosmetics: '[data-row="cosmetics"] input, [data-row="cosmetics"] button',
  events: '[data-row="events"] input',
  gives: '.add button',
  price: '#cc-price',
  starts: '#cc-starts',
  expires: '#cc-expires',
  uses: '#cc-uses',
  maxUses: '#cc-max',
  perAccount: '#cc-per',
  name: '#cc-name',
  note: '#cc-note',
};
