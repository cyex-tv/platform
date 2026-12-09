// The Seasons admin page (seasons.manage): the form rules the API checks too, and how a season's
// dates read. Pure, so they are tested.
import type { SeasonFieldsFragment } from '$lib/gql/graphql';

export type Season = SeasonFieldsFragment;
export const NAME_MAX = 50;

/** A key: 2 to 32 of a-z, 0-9 and _, starting with a letter. It can't change once made. */
export const validKey = (k: string) => /^[a-z][a-z0-9_]{1,31}$/.test(k);

/** A key suggested from a name: "Lunar New Year" → "lunar_new_year". */
export function keyFrom(name: string): string {
  const k = name
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^[^a-z]+/, '')
    .replace(/_+$/, '')
    .slice(0, 32)
    .replace(/_+$/, '');
  return k;
}

/** `MM-DD`, a day every year has (not 02-29). */
export function validDay(d: string): boolean {
  const m = /^(\d{2})-(\d{2})$/.exec(d);
  if (!m) return false;
  const [mo, da] = [Number(m[1]), Number(m[2])];
  const days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][mo - 1];
  return !!days && da >= 1 && da <= days;
}

/** `MM-DD` as people read it here: `12/01`. */
export const dayText = (d: string) => d.replace('-', '/');
/** `YYYY-MM-DD` as people read it here: `2027/02/06`. */
export const dateText = (d: string) => d.replaceAll('-', '/');

/** The default window, or that it moves (staff set each year's dates). */
export function windowText(s: Pick<Season, 'defaultStart' | 'defaultEnd' | 'moving'>): string {
  if (s.moving || !s.defaultStart || !s.defaultEnd) return 'Moving';
  return `${dayText(s.defaultStart)} to ${dayText(s.defaultEnd)}`;
}

/** A year's own window check: it starts in its year, ends on or after its start, and lasts at most 93 days. */
export function yearProblem(year: number, startsOn: string, endsOn: string): string | null {
  if (!Number.isInteger(year) || year < 2000 || year > 2200) return 'Enter a year from 2000 to 2200.';
  if (!/^\d{4}-\d{2}-\d{2}$/.test(startsOn) || !/^\d{4}-\d{2}-\d{2}$/.test(endsOn)) return 'Enter both dates.';
  if (!startsOn.startsWith(`${year}-`)) return `The window starts in ${year}.`;
  const days = (Date.parse(endsOn) - Date.parse(startsOn)) / 86_400_000;
  if (days < 0) return 'The window ends on or after its start.';
  if (days > 92) return 'A window lasts at most 93 days.';
  return null;
}

/** The form's problems: name, key (when made) and the default days of a fixed season. */
export function seasonProblems(f: { name: string; key: string; moving: boolean; start: string; end: string }, creating: boolean) {
  const name = f.name.trim();
  return {
    name: !name || [...name].length > NAME_MAX ? `Enter a name (1 to ${NAME_MAX} characters).` : null,
    key: creating && !validKey(f.key) ? 'Use 2 to 32 of a-z, 0-9 and _, starting with a letter.' : null,
    days: !f.moving && !(validDay(f.start) && validDay(f.end)) ? 'Enter both days as MM-DD (not 02-29).' : null,
  };
}
