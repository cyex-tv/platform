// Mock API: switchable global sets (ADR 0045). See ./mock-api.mjs. Three global sets: "Global" is
// active, "Global - Winter" is quiet and "Global - Halloween" has a pending schedule. They live in
// SETS, so the set editor opens them; the state (which is active, the schedule) is kept here.
import { ALL, member } from './emotes.mjs';
import { GLOBAL, SETS } from './set-data.mjs';
import { err } from './sets.mjs';

const WINTER = { id: '01JD8XSET000000000000WINTR', name: 'Global – Winter', kind: 'GLOBAL', capacity: 200, owner: null,
  emotes: ALL.slice(24, 34).map((e) => member(e)), editors: [], visibility: 'LISTED', createdAt: '2026-11-20T10:00:00.000Z' };
const HALLOWEEN = { id: '01JD8XSET0000000000HALLOWN', name: 'Global – Halloween', kind: 'GLOBAL', capacity: 200, owner: null,
  emotes: ALL.slice(34, 40).map((e) => member(e)), editors: [], visibility: 'LISTED', createdAt: '2026-11-21T10:00:00.000Z' };
SETS.push(WINTER, HALLOWEEN);

const inDays = (n) => new Date(Date.now() + n * 86_400_000).toISOString();
const state = {
  activeId: GLOBAL.id,
  schedule: { setId: HALLOWEEN.id, startsAt: inDays(10), endsAt: inDays(14), revertSetId: GLOBAL.id },
};

const globals = () => SETS.filter((s) => s.kind === 'GLOBAL').sort((a, b) => a.createdAt.localeCompare(b.createdAt));
const find = (id) => globals().find((s) => s.id === id);

export function globalSetsOut() {
  return {
    activeId: state.activeId,
    returnSetId: state.returnSetId ?? null,
    returnAt: state.returnAt ?? null,
    sets: globals().map((s) => ({ id: s.id, name: s.name, emoteCount: s.emotes.length, capacity: s.capacity, active: s.id === state.activeId, createdAt: s.createdAt })),
    schedule: state.schedule ? { ...state.schedule } : null,
  };
}

const forbidden = () => err('Requires global_set.edit.', 'forbidden');
const notFound = () => err('Not found.', 'not_found');

// The signed-in operations of this area, by operation name: null when the operation is not here.
export function signedInGlobalSets(op, body, v, ADMIN) {
  switch (op) {
    case 'GlobalSets':
      return ADMIN ? { data: { globalSets: globalSetsOut() } } : forbidden();
    case 'CreateGlobalSet': {
      if (!ADMIN) return forbidden();
      const name = (v.name ?? '').trim();
      if (!name || name.length > 100) return err('A set name is 1 to 100 characters.', 'bad_name');
      const from = v.copyFrom ? find(v.copyFrom) : null;
      if (v.copyFrom && !from) return notFound();
      const s = { id: `01JD8XSET0000000000NEW${String(globals().length + 1).padStart(3, '0')}`, name, kind: 'GLOBAL', capacity: from?.capacity ?? 200, owner: null,
        emotes: from ? from.emotes.map((m) => ({ ...m })) : [], editors: [], visibility: 'LISTED', createdAt: new Date().toISOString() };
      SETS.push(s);
      return { data: { createGlobalSet: { id: s.id, name: s.name } } };
    }
    case 'SetActiveGlobalSet': {
      if (!ADMIN) return forbidden();
      if (!find(v.id)) return notFound();
      state.activeId = v.id;
      const keep = body.query.includes('keepSchedule: true');
      const early = keep && state.schedule?.setId === v.id;
      state.returnSetId = early ? state.schedule.revertSetId : null;
      state.returnAt = early ? state.schedule.endsAt : null;
      if (!keep || early) state.schedule = null;
      else if (state.schedule?.endsAt) state.schedule.revertSetId = v.id;
      return { data: { setActiveGlobalSet: globalSetsOut() } };
    }
    case 'ScheduleGlobalSet': {
      if (!ADMIN) return forbidden();
      if (!find(v.id)) return notFound();
      const at = Date.parse(v.startsAt);
      if (!(at > Date.now())) return err('Choose a time in the future.', 'bad_schedule');
      if (v.endsAt && !(Date.parse(v.endsAt) > at)) return err('The switch back must come after the switch.', 'bad_schedule');
      state.returnAt = state.returnSetId = null;
      state.schedule = { setId: v.id, startsAt: v.startsAt, endsAt: v.endsAt ?? null, revertSetId: v.endsAt ? state.activeId : null };
      return { data: { scheduleGlobalSet: globalSetsOut() } };
    }
    case 'CancelGlobalSetSchedule':
      if (!ADMIN) return forbidden();
      state.schedule = null;
      return { data: { cancelGlobalSetSchedule: globalSetsOut() } };
    case 'DeleteSet': {
      // Only the global sets: the other sets are the sets area's.
      const s = find(v.id);
      if (!s) return null;
      if (!ADMIN) return forbidden();
      if (s.id === state.activeId || state.schedule?.setId === s.id || state.schedule?.revertSetId === s.id) return err('This set is active or scheduled. Switch to another first.', 'set_in_use');
      SETS.splice(SETS.indexOf(s), 1);
      return { data: { deleteSet: true } };
    }
    default:
      return null;
  }
}
