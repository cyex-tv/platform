// Mock API: signed in/sets. See ../mock-api.mjs.
import { ME_ID, ME_SUMMARY } from '../config.mjs';
import { member } from '../emotes.mjs';
import { CHANNELS } from '../account.mjs';
import { SETS } from '../set-data.mjs';
import { EDITOR_CHANNELS, EDITOR_OF, SHARED_SETS, editorChannels, editorOfOut, editorSets, flagsOn } from '../editors.mjs';
import { PUBLIC_ONLY, capRange, err, findEmote, findSet, forbidden, mayView, personalSlots, setOut, setRights } from '../sets.mjs';
import { badCursor, pageOf } from '../cursor.mjs';
import { nameRuleProblem } from '../names.mjs';

/**
 * The slot an update or remove means: by its name when given (`name`), else the emote's only slot.
 * A set can hold one emote several times under different names; without a name that is ambiguous.
 */
function slotOf(s, v) {
  const mine = s.emotes.filter((m) => m.emote.id === v.emoteId);
  if (v.name != null) {
    const m = mine.find((x) => x.name === v.name);
    return m ? { m } : { error: err('That emote isn’t in this set under that name.', 'not_found') };
  }
  if (mine.length > 1) return { error: err('This emote is in the set more than once; name the one to change.', 'member_ambiguous') };
  return mine.length ? { m: mine[0] } : { error: err('That emote isn’t in this set.', 'not_found') };
}

// The signed-in operations of this area, by operation name: null when the operation is not here.
let newSets = 0;
const histories = new WeakMap();
function logEdit(s, action, name, nextName = null) {
  const h = histories.get(s) ?? { actions: [], version: 0 };
  h.version++;
  h.actions.unshift({ action, name, nextName, actorId: ME_ID, actorName: ME_SUMMARY.displayName, at: new Date().toISOString() });
  h.actions.splice(100);
  histories.set(s, h);
}

export function signedInSets(op, body, v, ADMIN) {
  switch (op) {
    case 'SetHistory':
    case 'RestoreSetSnapshot': {
      const s = findSet(v.setId);
      if (!s || !mayView(s, true)) return err('Not found.', 'not_found');
      if (!setRights(s, ADMIN).emotes) return forbidden();
      const h = histories.get(s) ?? { actions: [], version: 0 };
      histories.set(s, h);
      // Simulate an earlier day with the last slot absent.
      h.previous ??= s.emotes.slice(0, -1).map((m) => ({ ...m }));
      const midnight = Math.floor((Date.now() + 3600000) / 86400000) * 86400000 - 3600000;
      const same = h.previous.filter((a) => s.emotes.some((b) => a.name === b.name && a.emote.id === b.emote.id)).length;
      const snapshots = s.owner?.id === ME_ID ? Array.from({ length: 7 }, (_, i) => ({
        at: new Date(midnight - i * 86400000).toISOString(), total: h.previous.length,
        added: h.previous.length - same, removed: s.emotes.length - same,
      })) : [];
      const version = String(h.version);
      if (op === 'SetHistory') return { data: { setHistory: { actions: h.actions, version, snapshots } } };
      if (!snapshots.some((x) => x.at === v.at)) return forbidden();
      if (v.expectedVersion !== version) return err('This set changed.', 'slot_changed');
      if (!snapshots[0].added && !snapshots[0].removed) return { data: { restoreSetSnapshot: false } };
      s.emotes = h.previous.map((m) => ({ ...m }));
      logEdit(s, 'restored', v.at);
      return { data: { restoreSetSnapshot: true } };
    }
    case 'MySets':
      return { data: { mySets: SETS.map(setOut), editorSets: editorSets().map(setOut), editorOf: editorOfOut() } };
    case 'MySetNames':
      return { data: { mySets: SETS.map((s) => ({ id: s.id, name: s.name, kind: s.kind, emotes: s.emotes.map((m) => ({ name: m.name, emote: { id: m.emote.id } })) })) } };
    case 'SetEditors': {
      const s = findSet(v.id);
      if (!s || !mayView(s, true)) return err('That set doesn’t exist.', 'not_found');
      if (!setRights(s, ADMIN).emotes) return forbidden();
      return { data: { setEditors: s.editors } };
    }
    // setNameClashes: the owner's, editors' and staff's check of a set's names against the channel's
    // 7TV, BTTV and FFZ sets. The mock "reads" them from the set itself: the Main set shares its
    // first names with the other providers, every other set has no clash. Names compare exactly.
    case 'SetNameClashes': {
      const s = findSet(v.id);
      if (!s || !mayView(s, true)) return err('That set doesn’t exist.', 'not_found');
      if (!setRights(s, ADMIN).emotes) return forbidden();
      const main = s.id.endsWith('MAIN');
      const other = main
        ? [['SEVEN_TV', 'CHANNEL', s.emotes.slice(0, 2).map((m) => m.name)], ['BTTV', 'GLOBAL', s.emotes.slice(1, 3).map((m) => m.name)], ['FFZ', 'GLOBAL', s.emotes.slice(1, 2).map((m) => m.name.toUpperCase())]]
        : [];
      const clashes = s.emotes.flatMap((m) => {
        const sources = other.filter(([, , names]) => names.includes(m.name)).map(([provider, scope]) => ({ provider, scope }));
        return sources.length ? [{ name: m.name, emote: m, sources }] : [];
      });
      return { data: { setNameClashes: { channel: main ? 'lumen' : null, clashes, checked: main ? ['SEVEN_TV', 'BTTV', 'FFZ'] : [], unavailable: [],
        note: main ? 'Twitch’s and Kick’s own emotes aren’t compared.' : 'This set isn’t shown in any channel yet, so there is nothing to compare it with.' } } };
    }
    case 'SetCapacityRange':
      return { data: { setCapacityRange: capRange(findSet(v.id), ADMIN) } };
    // The set menu: what you may do with one set (capacity range, grants, the channels you change).
    case 'SetMenu':
      return { data: { setCapacityRange: capRange(findSet(v.id), ADMIN), editorOf: editorOfOut(), myChannels: CHANNELS, editorChannels: editorChannels() } };
    case 'EditSet': {
      const s = findSet(v.id);
      const channels = { myChannels: CHANNELS, editorChannels: editorChannels() };
      // Private sets of others answer as if they did not exist; a visible set you can't edit is forbidden.
      if (!s || !mayView(s, true)) return { data: { set: null, setEditors: [], editorOf: editorOfOut(), ...channels } };
      if (!setRights(s, ADMIN).emotes) return forbidden();
      return { data: { set: { ...setOut(s), emotes: undefined }, setEditors: s.editors, editorOf: editorOfOut(), ...channels } };
    }
    // setEmotes: a page of a set's members, oldest first; query keeps the name in the set or the
    // emote's own name (any case, literally); perPage is 1 to 200, default 120.
    // The names dialog: the set's capacity and slots with a page of its members (names and ids).
    case 'SetSlots': {
      const s = findSet(v.id);
      if (!s || !mayView(s, true)) return { data: { set: null, setEmotes: { total: 0, items: [] } } };
      const all = [...s.emotes].sort((a, b) => a.addedAt.localeCompare(b.addedAt));
      const p = pageOf(all, v, 120, 200);
      if (!p) return badCursor();
      return { data: { set: { id: s.id, capacity: s.capacity, slotsUsed: s.emotes.length },
        setEmotes: { total: all.length, items: p.items.map((m) => ({ name: m.name, emote: { id: m.emote.id } })) } } };
    }
    case 'SetEmotes':
    case 'SetMembers': {
      const s = findSet(v.id);
      if (!s || !mayView(s, true)) return { data: { setEmotes: { total: 0, items: [], next: null } } };
      const q = (v.query ?? '').trim().toLowerCase();
      const all = [...s.emotes].sort((a, b) => a.addedAt.localeCompare(b.addedAt))
        .filter((m) => !q || m.name.toLowerCase().includes(q) || m.emote.name.toLowerCase().includes(q));
      const p = pageOf(all, v, 120, 200);
      if (!p) return badCursor();
      return { data: { setEmotes: { total: all.length, items: p.items, next: p.next } } };
    }
    case 'CreateSet': {
      const ownerId = v.input.ownerId || ME_ID;
      if (!flagsOn(ownerId).includes('SETS'))
        return err('Only the account’s owner and its editors with the sets permission can make sets for it.', 'forbidden');
      const owner = ownerId === ME_ID ? ME_SUMMARY : EDITOR_OF.find((g) => g.account.id === ownerId).account;
      const list = ownerId === ME_ID ? SETS : SHARED_SETS;
      if (v.input.kind === 'PERSONAL' && [...SETS, ...SHARED_SETS].some((s) => s.kind === 'PERSONAL' && s.owner?.id === ownerId))
        return err('You already have a personal set.', 'personal_set_exists');
      const visibility = v.input.visibility ?? 'LISTED';
      if (visibility !== 'LISTED' && !ADMIN) return PUBLIC_ONLY();
      if (v.input.kind === 'PERSONAL' && visibility === 'PRIVATE')
        return err('Personal sets can’t be private, and the global set is always listed.', 'bad_visibility');
      const s = { id: `01JD8XSETNEW${String(++newSets).padStart(14, "0")}`, name: v.input.name, kind: v.input.kind,
        capacity: v.input.kind === 'PERSONAL' ? 3 : 1000, capacityOverride: null, owner, emotes: [], editors: [], visibility, createdAt: new Date().toISOString() };
      list.push(s);
      return { data: { createSet: setOut(s) } };
    }
    case 'UpdateSet': {
      const s = findSet(v.id);
      if (!s || !mayView(s, true)) return err('Not found.', 'not_found');
      if (v.input.visibility && v.input.visibility !== (s.visibility ?? 'LISTED')) {
        if (s.kind === 'GLOBAL' || (s.kind === 'PERSONAL' && v.input.visibility === 'PRIVATE'))
          return err('Personal sets can’t be private, and the global set is always listed.', 'bad_visibility');
        if (!ADMIN) return PUBLIC_ONLY();
        s.visibility = v.input.visibility;
      }
      if (v.input.resetCapacity) {
        if (s.kind !== 'PERSONAL' || v.input.capacity != null) return err('Only a personal set has an override to take away, and not together with a capacity.', 'bad_capacity');
        if (!ADMIN) return err('A personal set’s slots come from your plan. Only staff can change them.', 'forbidden');
        s.capacityOverride = null;
        s.capacity = personalSlots(s);
      }
      if (v.input.capacity != null) {
        const c = v.input.capacity;
        if (!setRights(s, ADMIN).rename) return forbidden();
        if (s.kind === 'PERSONAL' && !ADMIN) return err('A personal set’s slots come from your plan. Only staff can change them.', 'forbidden');
        if (!Number.isInteger(c) || c < 1 || c > 1_000_000) return err('Capacity is a whole number from 1 to 1.000.000.', 'bad_capacity');
        const r = capRange(s, ADMIN);
        if (c > r.max) return err(`This set can have up to ${r.max.toLocaleString('de-DE')} slots.`, 'capacity_over_limit');
        if (c < s.emotes.length) return err('The set already holds more emotes than that.', 'capacity_too_low');
        s.capacity = c;
        if (s.kind === 'PERSONAL') s.capacityOverride = c;
      }
      if (v.input.name) {
        if (!setRights(s, ADMIN).rename) return forbidden();
        if (s.kind === 'PERSONAL') return err('A personal set keeps its name.', 'set_protected');
        s.name = v.input.name;
      }
      return { data: { updateSet: setOut(s) } };
    }
    case 'DeleteSet': {
      if (!findSet(v.id) || !mayView(findSet(v.id), true)) return err('Not found.', 'not_found');
      if (!setRights(findSet(v.id), ADMIN).manage) return forbidden();
      // The default and personal sets only go with sets.edit_any (ADMIN here); a deleted personal
      // set is made again, empty (the mock empties it in place).
      if (findSet(v.id).kind === 'PERSONAL') {
        if (!ADMIN) return err('A personal set can’t be deleted. Remove its emotes instead.', 'set_protected');
        findSet(v.id).emotes = [];
        return { data: { deleteSet: true } };
      }
      if (findSet(v.id).isDefault && !ADMIN) return err('The default set can’t be deleted. Remove its emotes or rename it instead.', 'set_protected');
      if ([...CHANNELS, ...EDITOR_CHANNELS].some((c) => c.activeSetId === v.id)) return err('A channel shows this set. Pick another active set first.', 'set_in_use');
      const list = SETS.some((s) => s.id === v.id) ? SETS : SHARED_SETS;
      list.splice(list.findIndex((s) => s.id === v.id), 1);
      return { data: { deleteSet: true } };
    }
    case 'AddSetEmote': {
      const s = findSet(v.setId);
      if (!s || !mayView(s, true)) return err('Not found.', 'not_found');
      if (!setRights(s, ADMIN).emotes) return forbidden();
      const e = findEmote(v.emoteId);
      if (!e) return err('Not found.', 'not_found');
      // A personal set takes only emotes approved for personal use (ADR 0039).
      if (s.kind === 'PERSONAL' && e.approvals?.personalUse !== 'APPROVED')
        return err(e.approvals?.personalUse === 'DENIED' ? 'That emote was not approved for personal use, so it can’t go in a personal set.'
          : 'That emote isn’t approved for personal use yet. A personal set takes only emotes approved for personal use.', 'personal_use_not_approved');
      // The name in the set: the alias when given (checked as a new name), else the emote's own.
      // Each name is a slot: the same emote can be in the set again under another name.
      const as = v.input?.name?.trim() || e.name;
      if (v.input?.name) {
        const bad = nameRuleProblem(as);
        if (bad) return err(bad.message, bad.code);
      }
      const holder = s.emotes.find((m) => m.name === as);
      const expected = v.input?.replaceEmoteId;
      const keep = v.input?.keepAs?.trim();
      if (expected != null && (!v.input?.name || holder?.emote.id !== expected))
        return err('That name changed. Check the set and try again.', 'slot_changed');
      if (holder?.emote.id === e.id) return err('This emote is already in the set under that name.', 'already_in_set');
      if (holder && !expected) return err('Another emote in this set has that name.', 'name_taken');
      if (keep != null) {
        if (!expected || !keep) return err('Choose a new name.', 'bad_name');
        const bad = nameRuleProblem(keep);
        if (bad) return err(bad.message, bad.code);
        if (s.emotes.some((m) => m.name === keep)) return err('That name is taken.', 'name_taken');
      }
      if (s.emotes.length - (holder && !keep ? 1 : 0) >= s.capacity) return err('The set is full.', 'set_full');
      if (holder) logEdit(s, keep ? 'renamed' : 'removed', holder.name, keep ?? null);
      if (holder && keep) holder.name = keep;
      else if (holder) s.emotes.splice(s.emotes.indexOf(holder), 1);
      // zeroWidth in the input is ignored: it is the emote's own flag (ADR 0071, addendum).
      s.emotes.push(member(e, as));
      logEdit(s, 'added', as);
      return { data: { addSetEmote: { name: as } } };
    }
    case 'UpdateSetEmote': {
      const own = findSet(v.setId);
      if (!own || !mayView(own, true)) return err('Not found.', 'not_found');
      if (!setRights(own, ADMIN).emotes) return forbidden();
      const { m, error } = slotOf(own, v);
      if (error) return error;
      if (v.input.name && v.input.name.trim() !== m.name) {
        const to = v.input.name.trim();
        const bad = nameRuleProblem(to);
        if (bad) return err(bad.message, bad.code);
        // Any slot holding the name, this emote's too, is name_taken (the API's key is (set, name)).
        if (own.emotes.some((x) => x.name === to)) return err('Another emote in this set has that name.', 'name_taken');
        logEdit(own, 'renamed', m.name, to);
        m.name = to;
      }
      // zeroWidth is ignored: the slot shows the emote's own flag.
      return { data: { updateSetEmote: { name: m.name, zeroWidth: m.emote.flags.zeroWidth } } };
    }
    case 'RemoveSetEmote': {
      const s = findSet(v.setId);
      if (!s || !mayView(s, true)) return err('Not found.', 'not_found');
      if (!setRights(s, ADMIN).emotes) return forbidden();
      // Removing what isn't there is fine (as before); only an emote with several names needs `name`.
      const { m, error } = slotOf(s, v);
      if (error && error.errors[0].extensions.code === 'member_ambiguous') return error;
      if (m) logEdit(s, 'removed', m.name);
      if (m) s.emotes = s.emotes.filter((x) => x !== m);
      return { data: { removeSetEmote: true } };
    }
    case 'RemoveSetEditor': {
      const s = findSet(v.setId);
      s.editors = s.editors.filter((e) => e.id !== v.accountId);
      if (v.accountId === ME_ID) SETS.splice(SETS.indexOf(s), 1);
      return { data: { removeSetEditor: true } };
    }
    default:
      return null;
  }
}
