// Mock API: set themes (ADR 0063, phase 2). See ../mock-api.mjs. The Main set starts with a Christmas
// theme and one of the owner's own. No approved link of mock/seasonal.mjs has its original in the Main
// set, so a few of its slots get stand-in versions. A switch really changes the set's emotes.
import { ALL } from './emotes.mjs';
import { SEASONS, emoteOf, seasonByKey, seasonOut } from './seasonal.mjs';
import { err, findSet, forbidden, mayView, setRights } from './sets.mjs';

const themeId = (n) => `01JD8XTHM${String(n).padStart(17, '0')}`;
let next = 1;
const STATE = new WeakMap();

const theme = (name, season = null) => ({ id: themeId(next++), name, season, automatic: false, timeZone: 'UTC', picks: new Map() });
/** Approved versions of a slot of the set, by season key. */
const VERSIONS = [{ christmas: [32, 35], halloween: [33] }, { christmas: [35] }, { christmas: [32], halloween: [33] }, { halloween: [33] }];
function suggested(s, slot, season) {
  const at = s.id.endsWith('MAIN') ? s.emotes.findIndex((m) => m.name === slot) - 4 : -1;
  const of = VERSIONS[at] ?? {};
  return (season ? (of[season.key] ?? []) : Object.values(of).flat()).map((i) => ALL[i]);
}
function fill(s, t) {
  if (!t.season) return t;
  for (const m of s.emotes) {
    const [first] = suggested(s, m.name, t.season);
    if (first) t.picks.set(m.name, first);
  }
  return t;
}
function stateOf(s) {
  if (!STATE.has(s)) {
    const st = { themes: [], active: null, endsWithSeason: false, normals: new Map() };
    if (s.id.endsWith('MAIN')) st.themes.push(fill(s, theme('Christmas', seasonByKey('christmas'))), theme('Subathon night'));
    STATE.set(s, st);
  }
  return STATE.get(s);
}

/** The last day of the season's window, while it runs today. */
function runningUntil(season) {
  if (!season) return null;
  const today = new Date().toISOString().slice(0, 10);
  const y = today.slice(0, 4);
  const own = season.years.find((x) => String(x.year) === y);
  const [from, to] = own ? [own.startsOn, own.endsOn] : season.defaultStart ? [`${y}-${season.defaultStart}`, `${y}-${season.defaultEnd}`] : ['9', '0'];
  return from <= today && today <= to ? to : null;
}

const normalOf = (st, m) => st.normals.get(m.name) ?? m.emote;
/** Shows `t` (null: the normal emotes) in the set's slots. */
function apply(s, st, t) {
  for (const m of s.emotes) {
    const normal = normalOf(st, m);
    const version = t?.picks.get(m.name);
    if (version) st.normals.set(m.name, normal);
    else st.normals.delete(m.name);
    m.emote = version ?? normal;
  }
  st.active = t?.id ?? null;
  if (!t) st.endsWithSeason = false;
}

const out = (s, st) => ({
  setId: s.id,
  activeId: st.active,
  endsWithSeason: st.endsWithSeason,
  themes: st.themes.map((t) => ({
    id: t.id, name: t.name, season: t.season ? seasonOut(t.season) : null, automatic: t.automatic, timeZone: t.timeZone,
    versions: s.emotes.filter((m) => t.picks.has(m.name)).length, runningUntil: runningUntil(t.season),
  })),
});

const FIELDS = { SetThemes: 'setThemes', CreateSetTheme: 'createSetTheme', SwitchSetTheme: 'switchSetTheme',
  SetThemeSlots: 'setThemeSlots', UpdateSetTheme: 'updateSetTheme', PickSetThemeVersion: 'pickSetThemeVersion', DeleteSetTheme: 'deleteSetTheme' };

export function signedInSetThemes(op, body, v, ADMIN, SETS) {
  const field = FIELDS[op];
  if (!field) return null;
  const wanted = v.id ?? v.themeId;
  const s = v.setId ? findSet(v.setId) : SETS.find((x) => stateOf(x).themes.some((t) => t.id === wanted));
  if (!s || !mayView(s, true)) return err('Not found.', 'not_found');
  if (!setRights(s, ADMIN).emotes) return forbidden();
  if (op !== 'SetThemes' && s.kind !== 'CHANNEL') return err('Only channel sets have themes.', 'invalid_set_kind');
  const st = stateOf(s);
  const t = st.themes.find((x) => x.id === wanted);
  const answer = () => ({ data: { [field]: out(s, st) } });
  const reapply = () => st.active && apply(s, st, st.themes.find((x) => x.id === st.active));
  switch (op) {
    case 'SetThemes':
      return answer();
    case 'SetThemeSlots':
      return { data: { setThemeSlots: s.emotes
        .map((m) => ({ name: m.name, emote: normalOf(st, m), version: t.picks.get(m.name) ?? null, suggestions: suggested(s, m.name, t.season) }))
        .filter((x) => x.version || x.suggestions.length).sort((a, b) => a.name.localeCompare(b.name)) } };
    case 'CreateSetTheme': {
      const season = v.season ? SEASONS.find((x) => x.key === v.season && !x.retired) : null;
      if (v.season && !season) return err('That season doesn’t exist.', 'unknown_season');
      const name = season?.name ?? v.name?.trim();
      if (!name || name.length > 50) return err('A theme name is 1 to 50 characters.', 'bad_theme');
      if (st.themes.some((x) => x.name.toLowerCase() === name.toLowerCase())) return err('This set has a theme with that name or season already.', 'theme_exists');
      if (st.themes.length >= 20) return err('A set takes up to 20 themes.', 'too_many_themes');
      st.themes.push(fill(s, theme(name, season)));
      return answer();
    }
    case 'UpdateSetTheme':
      if (v.automatic && !t.season) return err('Only a season’s theme can follow its dates.', 'bad_theme');
      if (v.name) t.name = v.name.trim();
      if (v.timeZone) t.timeZone = v.timeZone;
      if (v.automatic != null) t.automatic = v.automatic;
      if (t.automatic && !st.active && runningUntil(t.season)) {
        apply(s, st, t);
        st.endsWithSeason = true;
      }
      return answer();
    case 'SwitchSetTheme':
      if (v.themeId && !t) return err('Not found.', 'not_found');
      if (v.untilSeasonEnds && !runningUntil(t?.season)) return err('That theme’s season isn’t running now.', 'season_not_running');
      apply(s, st, t ?? null);
      st.endsWithSeason = !!v.untilSeasonEnds;
      return answer();
    case 'PickSetThemeVersion': {
      if (!s.emotes.some((m) => m.name === v.name)) return err('Not found.', 'not_found');
      const e = v.emoteId ? emoteOf(v.emoteId) : null;
      if (v.emoteId && !e) return err('Not found.', 'not_found');
      if (e) t.picks.set(v.name, e);
      else t.picks.delete(v.name);
      reapply();
      return answer();
    }
    case 'DeleteSetTheme':
      if (st.active === t.id) apply(s, st, null);
      st.themes = st.themes.filter((x) => x !== t);
      return answer();
  }
}
