import { describe, expect, it } from 'vitest';
import { filterChips, groupChange, groupOf, groupPrefs, groupState, kindInfo, KIND_GROUPS, RETIRED_KINDS } from './prefs';

const pref = (kind: string, required = false) => ({ kind, notify: true, toast: true, required });

describe('notification kinds in words', () => {
  it('names every kind the API lists today', () => {
    const api = [
      'emote.approved', 'emote.approvals_changed', 'emote.visibility_changed', 'emote.failed', 'emote.taken_down', 'emote.merged', 'emote.restored', 'emote.import_finished', 'seasonal_link.approved', 'seasonal_link.rejected', 'emote.transfer_requested', 'emote.transferred', 'emote.transfer_declined',
      'emote.transfer_cancelled', 'editor.added', 'editor.changed', 'editor.removed', 'set.editor_added', 'account.identity_linked', 'account.identity_unlinked', 'cosmetic.granted', 'cosmetic.revoked', 'account.cosmetics_changed', 'order.sold_out',
      'account.instant_approval', 'account.avatar_removed', 'account.offline_screen_removed', 'account.api_token_added', 'account.api_token_revoked', 'account.uploads_stopped', 'role.assigned', 'role.unassigned', 'channel.active_set_changed', 'event_set.earned', 'event_set.revoked', 'webhook.disabled', 'developer_app.revoked', 'developer_app.restored', 'developer_app.scopes_changed', 'subscription.gift_received', 'subscription.gift_revoked', 'subscription.days_added', 'subscription.days_removed', 'site.announcement', 'staff.message',
    ];
    const known = KIND_GROUPS.flatMap((g) => g.kinds.map((k) => k.kind));
    expect(known.sort()).toEqual([...api].sort());
  });

  it('has no switch for the retired transfer request kinds, but still words old ones', () => {
    const groups = groupPrefs([pref('emote.transfer_requested', true), pref('emote.transfer_declined'), pref('emote.transferred'), pref('emote.transfer_cancelled')]);
    expect(groups.flatMap((g) => g.items.map((i) => i.kind))).toEqual(['emote.transferred', 'emote.transfer_cancelled']);
    expect([...RETIRED_KINDS].sort()).toEqual(['emote.rejected', 'emote.transfer_declined', 'emote.transfer_requested']);
    expect(groupOf('emote.transfer_requested')).toBe('transfers');
  });

  it('puts the API’s kinds in the site’s groups, unknown ones in Other', () => {
    const groups = groupPrefs([pref('cosmetic.granted'), pref('emote.taken_down', true), pref('emote.new_thing')]);
    expect(groups.map((g) => g.id)).toEqual(['review', 'cosmetics', 'other']);
    expect(groups[0].items[0]).toMatchObject({ kind: 'emote.taken_down', label: 'Taken down', required: true });
    expect(groups[2].items[0].label).toBe('emote.new_thing');
    expect(kindInfo('x').label).toBe('x');
  });

  it('offers a chip per group that has notifications, with counts', () => {
    const chips = filterChips(['emote.approved', 'emote.rejected', 'cosmetic.granted', 'mystery']);
    expect(chips).toEqual([
      { id: 'all', label: 'All', count: 4 },
      { id: 'review', label: 'Your uploads', count: 2 },
      { id: 'cosmetics', label: 'Cosmetics', count: 1 },
      { id: 'other', label: 'Other', count: 1 },
    ]);
    expect(groupOf('editor.added')).toBe('editors');
    expect(filterChips([])).toEqual([{ id: 'all', label: 'All', count: 0 }]);
  });
});

describe('a category switch', () => {
  const p = (kind: string, notify: boolean, toast: boolean, required = false) => ({ kind, notify, toast, required });
  it('is on, off or mixed by the switches it can change', () => {
    expect(groupState([p('a', true, true), p('b', true, true)], 'notify')).toBe('on');
    expect(groupState([p('a', false, true), p('b', false, true)], 'notify')).toBe('off');
    expect(groupState([p('a', true, true), p('b', false, true)], 'notify')).toBe('mixed');
    // An always-on kind isn't counted for Notify; Pop up counts only kinds that notify.
    expect(groupState([p('a', true, true, true), p('b', false, true)], 'notify')).toBe('off');
    expect(groupState([p('a', true, true, true)], 'notify')).toBe('none');
    expect(groupState([p('a', true, false), p('b', false, true)], 'toast')).toBe('off');
    expect(groupState([p('a', false, true)], 'toast')).toBe('none');
  });
  it('turns a mixed or off category all on, an on one all off, sending only what changes', () => {
    expect(groupChange([p('a', true, true), p('b', false, false)], 'notify')).toEqual([{ kind: 'b', notify: true, toast: false }]);
    expect(groupChange([p('a', true, true), p('b', true, false), p('c', true, true, true)], 'notify')).toEqual([
      { kind: 'a', notify: false, toast: true },
      { kind: 'b', notify: false, toast: false },
    ]);
    expect(groupChange([p('a', true, false), p('b', false, false)], 'toast')).toEqual([{ kind: 'a', notify: true, toast: true }]);
    expect(groupChange([p('a', true, true), p('b', true, true)], 'toast')).toEqual([
      { kind: 'a', notify: true, toast: false },
      { kind: 'b', notify: true, toast: false },
    ]);
    expect(groupChange([p('a', true, true, true)], 'notify')).toEqual([]);
  });
});
