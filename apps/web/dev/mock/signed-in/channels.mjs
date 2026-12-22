// Mock API: signed in/channels. See ../mock-api.mjs.
import { CHANNELS } from '../account.mjs';
import { SETS } from '../set-data.mjs';
import { EDITOR_OF, SHARED_SETS, coversSet, editorChannels, editorOfOut, editorSets, flagsOn } from '../editors.mjs';
import { ME_ID, ME_SUMMARY } from '../config.mjs';
import { err, findSet } from '../sets.mjs';
import { addSchedule, handPick, removeSchedule, schedulesOf } from '../set-schedules.mjs';

// The signed-in operations of this area, by operation name: null when the operation is not here.
export function signedInChannels(op, body, v, ADMIN) {
  switch (op) {
    case 'MyChannels': {
      const short = (s) => ({ id: s.id, name: s.name, kind: s.kind, owner: s.owner ? { id: s.owner.id } : null });
      return { data: { myChannels: CHANNELS.map((c) => ({ separateSets: false, ...c })), mySets: SETS.map(short), editorChannels: editorChannels().map((c) => ({ separateSets: false, ...c })), editorSets: editorSets().map(short), editorOf: editorOfOut() } };
    }
    case 'UpdateChannel': {
      const c = [...CHANNELS, ...editorChannels()].find((x) => x.platform === v.platform && x.platformChannelId === v.id);
      const held = c ? flagsOn(c.account.id) : [];
      // Picking the active set: SETS (or CHANNELS, as before); the other settings: CHANNELS.
      if (!c || (!held.includes('CHANNELS') && !held.includes('SETS')))
        return err('Only the channel’s owner and its account editors can change it.', 'forbidden');
      const settings = [v.input.allowPersonalEmotes, v.input.modifiers].some((x) => x !== undefined && x !== null);
      if (settings && !held.includes('CHANNELS'))
        return err('Only the channel’s owner and its account editors with the channel settings permission can change its settings.', 'forbidden');
      if (v.input.activeSetId) {
        const target = findSet(v.input.activeSetId);
        // A set of the channel owner's, or of any account you manage sets of (ADR 0048).
        if (!target || target.kind !== 'CHANNEL' || !activatable(c).some((g) => g.sets.some((s) => s.id === target.id)))
          return err('You can only put a channel set here that you manage.', 'invalid_active_set');
      }
      if (v.input.separateSets != null) {
        if (c.account.id !== ME_ID) return err('Owner only.', 'forbidden');
        if (!v.input.separateSets && v.input.activeSetId == null) return err('Choose a set.', 'invalid_active_set');
        for (const peer of CHANNELS) peer.separateSets = v.input.separateSets;
      }
      if (v.input.activeSetId != null) {
        for (const peer of !c.separateSets && c.account.id === ME_ID ? CHANNELS : [c]) {
          peer.activeSetId = v.input.activeSetId || null;
          handPick(peer, peer.activeSetId);
        }
      }
      if (v.input.allowPersonalEmotes !== undefined && v.input.allowPersonalEmotes !== null) c.allowPersonalEmotes = v.input.allowPersonalEmotes;
      if (v.input.modifiers) c.modifiers = v.input.modifiers;
      return { data: { updateChannelSettings: { activeSetId: c.activeSetId, allowPersonalEmotes: c.allowPersonalEmotes, modifiers: c.modifiers ?? 'ALL' } } };
    }
    case 'ChannelActivatableSets': {
      const c = [...CHANNELS, ...editorChannels()].find((x) => x.platform === v.platform && x.platformChannelId === v.id);
      return { data: { channelActivatableSets: c ? activatable(c) : [] } };
    }
    // Set schedules (ADR 0065): changed by the owner and account editors with SCHEDULES (ADR 0014,
    // amendment 2026/12/22); read by those and editors with SETS or CHANNELS, who pick the set by hand.
    case 'ChannelSetSchedules':
    case 'AddSetSchedule':
    case 'RemoveSetSchedule': {
      const c = [...CHANNELS, ...editorChannels()].find((x) => x.platform === v.platform && x.platformChannelId === v.id);
      if (!c) return err('Not found.', 'not_found');
      const held = flagsOn(c.account.id);
      if (!['SCHEDULES', 'CHANNELS', 'SETS'].some((f) => held.includes(f))) return err('Only the channel owner and their account editors can see its set schedules.', 'forbidden');
      if (op !== 'ChannelSetSchedules' && !held.includes('SCHEDULES'))
        return err('Only the channel owner and account editors with the set schedules permission can schedule its sets.', 'forbidden');
      const field = op === 'ChannelSetSchedules' ? 'channelSetSchedules' : op === 'AddSetSchedule' ? 'addSetSchedule' : 'removeSetSchedule';
      if (op === 'AddSetSchedule') {
        schedulesOf(c);
        const refused = addSchedule(c, v.input);
        if (refused) return refused;
      }
      if (op === 'RemoveSetSchedule') {
        const refused = removeSchedule(c, v.scheduleId);
        if (refused) return refused;
      }
      return { data: { [field]: schedulesOf(c) } };
    }
    // The profile (your profile is your dashboard): channels and sets, roles, editors.
    default:
      return null;
  }
}

// The sets you may make `c`'s active set, grouped by owner: the channel owner's (those your grant
// covers), yours, then the accounts you edit with SETS. Empty when you may not pick its set.
function activatable(c) {
  const held = flagsOn(c.account.id);
  if (!held.includes('SETS') && !held.includes('CHANNELS')) return [];
  const owners = [c.account, ...(c.account.id === ME_ID ? [] : [ME_SUMMARY]), ...EDITOR_OF.filter((g) => g.permissions.includes('SETS')).map((g) => g.account)];
  const seen = new Set();
  const out = [];
  for (const a of owners) {
    if (seen.has(a.id)) continue;
    seen.add(a.id);
    const sets = [...SETS, ...SHARED_SETS].filter((s) => s.kind === 'CHANNEL' && s.owner?.id === a.id && (a.id === ME_ID || coversSet(a.id, s.id)));
    if (sets.length)
      out.push({ account: { id: a.id, displayName: a.displayName, avatar: a.avatar ?? null }, sets: sets.map((s) => ({ id: s.id, name: s.name, visibility: s.visibility ?? 'LISTED', capacity: s.capacity, slotsUsed: s.emotes?.length ?? 0 })) });
  }
  return out;
}
