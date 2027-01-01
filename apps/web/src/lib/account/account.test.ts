import { describe as suite, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import { deleteMessage, exportMessage, unlinkMessage } from './errors';
import { exportFilename } from './export';
import { badge, describe, parsePayload } from './notifications';

const j = (o: unknown) => JSON.stringify(o);
const strip = (s: string) => s.replace(/[⁨⁩]/g, '');

suite('parsePayload', () => {
  it('reads an object', () => expect(parsePayload('{"a":1}')).toEqual({ a: 1 }));
  it('survives malformed JSON, non-objects and empties', () => {
    for (const bad of ['{', 'nope', '', '[1,2]', '"x"', '12', 'null', undefined, null]) expect(parsePayload(bad)).toEqual({});
  });
});

suite('describe', () => {
  it('emote.approved links to the emote', () => {
    const site = describe('site.announcement', j({ title: 'Winter event', text: 'Short', details: 'Longer\ntext', link_url: '/shop' }));
    expect(site.text.replace(/[\u2066-\u2069]/g, '')).toBe('Winter event: Longer text');
    expect(site.href).toBe('/shop');
    expect(describe('site.announcement', j({ title: 'News', link_url: 'https://elsewhere.example' })).href).toBeNull();
    const l = describe('emote.approved', j({ emote_id: 'E1', name: 'KEKW' }));
    expect(strip(l.text)).toBe('KEKW was approved.');
    expect(l.href).toBe('/emotes/E1');
    expect(l.icon).toBe('check');
  });
  it('emote.approved says where the two approvals stand when the payload has them', () => {
    const l = describe('emote.approved', j({ emote_id: 'E1', name: 'KEKW', public_listing: 'approved', personal_use: 'pending' }));
    expect(strip(l.text)).toBe('KEKW was approved. Public listing approved, personal use pending review.');
    const d = describe('emote.approved', j({ name: 'KEKW', public_listing: 'approved', personal_use: 'denied', reason: 'Not for chat.' }));
    expect(strip(d.text)).toBe('KEKW was approved. Public listing approved, personal use denied. Reason: Not for chat.');
  });
  it('emote.import_finished says how many came in from where', () => {
    const l = describe('emote.import_finished', j({ provider: '7tv', imported: 12, skipped: 2, failed: 1 }));
    expect(l.text).toBe('Your import from 7TV is done: 12 emotes came in. 3 were left out.');
    expect(l.href).toBe('/me');
    expect(describe('emote.import_finished', j({ provider: 'ffz', imported: 1 })).text).toBe('Your import from FFZ is done: 1 emote came in.');
    expect(describe('emote.import_finished', j({ provider: '<x>', imported: 'many' })).text).toBe('Your import from another site is done: 0 emotes came in.');
  });
  it('emote.approvals_changed names each decision and the reason', () => {
    const l = describe('emote.approvals_changed', j({ emote_id: 'E3', name: 'Pog', public_listing: 'approved', personal_use: 'approved' }));
    expect(strip(l.text)).toBe('Pog: public listing approved, personal use approved.');
    expect(l.href).toBe('/emotes/E3');
    expect(l.icon).toBe('check');
    const d = describe('emote.approvals_changed', j({ name: 'Pog', public_listing: 'approved', personal_use: 'denied', reason: 'Too noisy.' }));
    expect(strip(d.text)).toBe('Pog: public listing approved, personal use denied. Reason: Too noisy.');
    expect(d.icon).toBe('x');
    expect(strip(describe('emote.approvals_changed', '{}').text)).toBe('Your emote: approvals updated.');
    expect(describe('emote.approvals_changed', j({ emote_id: '../x', public_listing: 'weird' })).href).toBeNull();
    expect(strip(describe('emote.approvals_changed', j({ name: '<b>x</b>', public_listing: '<i>' })).text)).toBe('<b>x</b>: approvals updated.');
  });
  it('emote.visibility_changed says what staff made of it', () => {
    const l = describe('emote.visibility_changed', j({ emote_id: 'E4', name: 'Pog', visibility: 'private', was: 'public' }));
    expect(strip(l.text)).toBe('Staff made Pog private.');
    expect(l.href).toBe('/emotes/E4');
    expect(describe('emote.visibility_changed', '{}').text).toBe('Staff changed who sees one of your emotes.');
  });
  it('emote.rejected carries the reason', () => {
    const l = describe('emote.rejected', j({ emote_id: 'E2', name: 'Pog', reason: 'Too blurry.' }));
    expect(strip(l.text)).toBe('Pog was rejected. Reason: Too blurry.');
    expect(l.href).toBe('/emotes/E2');
  });
  it('emote.merged reads per role and links to the target', () => {
    const p = { source_id: 'S1', source_name: 'Pogg', target_id: 'T1', target_name: 'Pog', emote_id: 'T1', name: 'Pog' };
    expect(strip(describe('emote.merged', j({ ...p, role: 'source' })).text)).toBe('Pogg was merged into Pog. Its page and links now redirect there.');
    expect(strip(describe('emote.merged', j({ ...p, role: 'target' })).text)).toBe('Pogg was merged into your emote Pog. Sets using it now use yours.');
    expect(strip(describe('emote.merged', j({ ...p, role: 'both' })).text)).toBe('Pogg was merged into Pog.');
    expect(describe('emote.merged', j({ ...p, role: 'source' })).href).toBe('/emotes/T1');
    expect(strip(describe('emote.restored', j({ emote_id: 'E1', name: 'Pog', sets: 2 })).text)).toBe('Staff restored Pog. It is back in 2 sets.');
    expect(describe('emote.restored', j({ emote_id: 'E1', name: 'Pog', sets: 0 })).href).toBe('/emotes/E1');
  });
  it('emote.taken_down is understood too', () => {
    expect(strip(describe('emote.taken_down', j({ name: 'X', reason: 'Copy' })).text)).toBe('X was taken down. Reason: Copy');
  });
  it('editor kinds read from the editor’s side', () => {
    const p = { role: 'editor', owner_id: 'O1', owner_name: 'Ana', editor_name: 'Me' };
    expect(strip(describe('editor.added', j(p)).text)).toBe('Ana added you as an editor on their account.');
    expect(describe('editor.added', j(p)).href).toBe('/users/O1');
    expect(strip(describe('editor.changed', j(p)).text)).toBe('Ana updated your editor permissions.');
    expect(strip(describe('editor.removed', j(p)).text)).toBe('You’re no longer an editor on Ana’s account.');
    expect(describe('editor.removed', j(p)).href).toBeNull();
  });
  it('editor kinds read from the owner’s side', () => {
    const p = { role: 'owner', editor_name: 'Bo' };
    expect(strip(describe('editor.added', j(p)).text)).toBe('Bo is now an editor on your account.');
    expect(strip(describe('editor.changed', j(p)).text)).toBe('Bo’s permissions on your account were updated.');
    expect(strip(describe('editor.removed', j(p)).text)).toBe('Bo is no longer an editor on your account.');
    expect(describe('editor.removed', j(p)).href).toBe('/me/settings/editors');
  });
  it('an editor’s removal says what ended with it, to the owner only', () => {
    const p = { role: 'owner', editor_name: 'Bo', ended: { channels: ['ana_live', 'ana_k'], webhooks: 1, set_editors: 2 } };
    expect(strip(describe('editor.removed', j(p)).text)).toBe(
      'Bo is no longer an editor on your account. No emote set is active on ana_live, ana_k now: what was shown there isn’t yours and went too. A webhook they set up is off. 2 places as editor of single sets ended too, their own or ones they gave.',
    );
    // Bo's own place on one set, and nobody else's.
    expect(strip(describe('editor.removed', j({ ...p, ended: { channels: [], webhooks: 0, set_editors: 1 } })).text)).toBe('Bo is no longer an editor on your account. One place as editor of a single set ended too, their own or one they gave.');
    expect(strip(describe('editor.changed', j({ ...p, ended: { channels: [], webhooks: 3, set_editors: 0 } })).text)).toBe('Bo’s permissions on your account were updated. 3 webhooks they set up are off.');
    expect(strip(describe('editor.removed', j({ ...p, ended: { channels: 'x', webhooks: -1, set_editors: '2' } })).text)).toBe('Bo is no longer an editor on your account.');
    expect(strip(describe('editor.removed', j({ ...p, role: 'editor', owner_name: 'Ana' })).text)).toBe('You’re no longer an editor on Ana’s account.');
  });
  it('a webhook that was turned off says why', () => {
    expect(strip(describe('webhook.disabled', j({ login: 'ana_live' })).text)).toBe('A webhook for ana_live was turned off after too many failed deliveries. Fix your endpoint, then turn it back on.');
    expect(strip(describe('webhook.disabled', j({ login: 'ana_live', reason: 'editor_removed' })).text)).toBe(
      'A webhook for ana_live was turned off because the editor who set it up can’t manage the channel any more. If you still need it, turn it back on.',
    );
  });
  it('a new set editor and a linked or unlinked platform are said in words', () => {
    const p = { role: 'owner', set_id: '9', set_name: 'Main', owner_id: '1', owner_name: 'Ana', editor_id: '2', editor_name: 'Bo', actor_id: '3', actor_name: 'Cy' };
    expect(strip(describe('set.editor_added', j(p)).text)).toBe('Cy made Bo an editor of the set Main.');
    expect(describe('set.editor_added', j(p)).href).toBe('/sets/9');
    expect(strip(describe('set.editor_added', j({ ...p, role: 'editor' })).text)).toBe('You can edit the set Main of Ana now.');
    expect(strip(describe('account.identity_linked', j({ platform: 'kick', login: 'ana_k' })).text)).toBe('The Kick account ana_k was linked and can sign in here now. If this wasn’t you, unlink it and sign out everywhere.');
    expect(strip(describe('account.identity_unlinked', j({ platform: 'twitch' })).text)).toBe('A Twitch account was unlinked. Every other session was signed out.');
  });

  it('cosmetic kinds name the paint or badge', () => {
    expect(strip(describe('cosmetic.granted', j({ kind: 'paint', name: 'Sunrise', reason: 'Thanks' })).text)).toBe(
      'You received the Sunrise paint. Reason: Thanks',
    );
    expect(strip(describe('cosmetic.revoked', j({ kind: 'badge', name: 'Early' })).text)).toBe('The Early badge was removed from your account.');
    expect(describe('account.cosmetics_changed', j({ badge_id: 'B1', paint_id: null, font_id: null }))).toMatchObject({ text: 'Staff changed the badge, paint or name font your account shows.', href: '/me/cosmetics' });
    const soldOut = describe('order.sold_out', j({ order_id: '42', name: 'Gold' }));
    expect(strip(soldOut.text)).toBe('Gold had sold out before your payment arrived. Its price is on its way back to you.');
    // The page that lists the orders.
    expect(soldOut.href).toBe('/me/settings/billing');
    expect(describe('cosmetic.granted', j({ kind: 'paint' })).href).toBe('/me/cosmetics');
  });

  it('cosmetics from a subscription are one line that leads to the subscription page', () => {
    const items = ['Deep Thaw', 'Scarlet Sleigh'].map((name) => ({ kind: 'paint', cosmetic_id: '1', name }));
    const p = { ...items[0], via: 'subscriber_reward', months: 0 };
    const href = '/me/subscription#monthly-h';
    expect(describe('cosmetic.granted', j({ ...p, items }))).toMatchObject({ text: 'Your new monthly cosmetics are here.', href });
    expect(describe('cosmetic.granted', j({ ...p, months: 1, items })).text).toBe('Your cosmetics for 1 month of subscription are here.');
    expect(describe('cosmetic.granted', j({ ...p, months: 6, items })).text).toBe('Your cosmetics for 6 months of subscription are here.');
    // A single one is named, and so are those from before bundles were one notification.
    const one = describe('cosmetic.granted', j(p));
    expect(strip(one.text)).toBe('You received the Deep Thaw paint.');
    expect(one.href).toBe(href);
    // Nothing odd in the payload breaks the line.
    for (const bad of [{ items: 'x' }, { items: [] }, { items: null }, { items: {} }]) expect(strip(describe('cosmetic.granted', j({ ...p, ...bad })).text)).toBe('You received the Deep Thaw paint.');
    for (const months of [-1, 1.5, '<b>', null, 1e400]) expect(describe('cosmetic.granted', j({ ...p, items, months })).text).toBe('Your new monthly cosmetics are here.');
  });

  it('words the staff instant approval flag both ways', () => {
    expect(describe('account.instant_approval', j({ enabled: true })).text).toMatch(/^Staff gave your account instant approval\./);
    expect(describe('account.instant_approval', j({ enabled: false })).text).toMatch(/^Staff removed instant approval/);
    expect(strip(describe('account.api_token_added', j({ name: 'Chat bot', expires_at: null })).text)).toBe('Staff created an API token for you: Chat bot. Show it once in your account settings.');
    expect(strip(describe('account.avatar_removed', j({ reason: 'Not allowed' })).text)).toBe('Staff removed your profile picture. Your Twitch or Kick picture shows instead. Reason: Not allowed');
    expect(strip(describe('account.offline_screen_removed', j({ reason: 'Not allowed' })).text)).toBe('Staff removed your offline screen. Viewers see the usual offline page instead. Reason: Not allowed');
  });

  it('says what staff took back or stopped, until when, and opens where to look', () => {
    const token = describe('account.api_token_revoked', j({ name: 'Chat bot' }));
    expect(strip(token.text)).toBe('Staff revoked the API token they made for you: Chat bot. What still uses it has stopped working.');
    expect(token.href).toBe('/me/settings/account#token-h');

    const until = describe('account.uploads_stopped', j({ what: 'avatar', until: '2027-01-15T12:00:00.000Z', reason: 'Not yours' }));
    expect(strip(until.text)).toBe('Staff stopped you uploading profile pictures until 2027/01/15. You can still use the ones you have. Reason: Not yours');
    expect(until.href).toBe('/me/settings/picture');
    expect(strip(describe('account.uploads_stopped', j({ what: 'offline_screen', until: null, reason: 'Adverts' })).text)).toBe(
      'Staff stopped you uploading offline screens for good. You can still use the ones you have. Reason: Adverts',
    );

    const emotes = describe('account.uploads_stopped', j({ what: 'emote', until: null, reason: null }));
    expect(emotes.text).toBe('Staff stopped you uploading emotes for good. You can still use the ones you have.');
    // What a restriction is, and how to ask about it.
    expect(emotes.href).toBe('/help/account-restricted');

    const set = describe('event_set.revoked', j({ event_id: 'E1', slug: 'winter-26', title: 'Winter 26', reason: 'Given by mistake' }));
    expect(strip(set.text)).toBe('Staff took back the event set from Winter 26. Its emotes no longer show where you chat. Reason: Given by mistake');
    expect(set.href).toBe('/events/winter-26');
    expect(strip(describe('event_set.revoked', j({ slug: 'x', title: 'X', reason: null })).text)).not.toContain('Reason');
  });

  it('a role that was given or taken is named', () => {
    const given = describe('role.assigned', j({ role: 'Artist' }));
    expect(strip(given.text)).toBe('Staff gave you the role Artist.');
    expect(given.href).toBe('/me');
    expect(strip(describe('role.unassigned', j({ role: 'Artist' })).text)).toBe('Staff took the role Artist from you. What only that role allowed no longer works.');
  });

  it('a channel’s changed set says what chat shows now, and opens that channel', () => {
    const p = { platform: 'twitch', channel_id: '141981764', login: 'ana_live', set_id: '9', set_name: 'Main', reason: null };
    const picked = describe('channel.active_set_changed', j(p));
    expect(strip(picked.text)).toBe('Staff picked the set Main for your Twitch channel ana_live. Chat there shows its emotes until you pick another one.');
    expect(picked.href).toBe('/me/settings/dashboard?panel=settings&channel=twitch%3A141981764');
    const none = 'Chat there shows no emotes of a set until you pick another one.';
    expect(strip(describe('channel.active_set_changed', j({ ...p, platform: 'kick', set_id: null, set_name: null })).text)).toBe(`Staff took the set off your Kick channel ana_live. ${none}`);
    // With a reason, the set named is the one that left.
    expect(strip(describe('channel.active_set_changed', j({ ...p, reason: 'set_hidden' })).text)).toBe(`Staff hid the set Main, and it left your Twitch channel ana_live. ${none}`);
    // Another set is on by a schedule: this one was only next.
    expect(strip(describe('channel.active_set_changed', j({ ...p, reason: 'set_hidden_later' })).text)).toBe(
      'Staff hid the set Main, so your Twitch channel ana_live can’t go back to it when its set schedule is over. Pick another one for then.',
    );
    expect(strip(describe('channel.active_set_changed', j({ ...p, reason: 'editor_removed' })).text)).toBe(
      `The set Main left your Twitch channel ana_live: the editor who put it there can’t pick sets for you any more. ${none}`,
    );
    expect(strip(describe('channel.active_set_changed', j({ ...p, reason: 'something_new' })).text)).toBe(`The set Main left your Twitch channel ana_live. ${none}`);
  });

  it('an earned event set names the event and opens its page', () => {
    const n = describe('event_set.earned', j({ event_id: 'E1', slug: 'winter-26', title: 'Winter 26', set_id: 'S1', source: 'claim' }));
    expect(strip(n.text)).toBe('You earned the event set from Winter 26. Its emotes now show wherever you chat.');
    expect(n.href).toBe('/events/winter-26');
    expect(describe('event_set.earned', j({})).href).toBeNull();
  });
  it('old transfer requests read as what happened, with nothing to answer (requests are retired)', () => {
    const p = { emote_id: 'E1', name: 'Pog', request_id: 'R1', from_name: 'Ana', to_name: 'Bo', actor_name: 'Bo' };
    const asked = describe('emote.transfer_requested', j({ ...p, role: 'owner' }));
    expect(strip(asked.text)).toBe('Bo requested to transfer Pog to Bo. Transfer requests are no longer supported; only cyex.tv staff can transfer emotes.');
    expect(asked.href).toBe('/emotes/E1');
    expect('request' in asked).toBe(false);
    expect(strip(describe('emote.transfer_requested', j({ ...p, to_id: 'B1', actor_id: 'B1' })).text)).toMatch(/^Bo requested to transfer Pog to themselves\./);
    // Withdrawn when requests were retired: both sides are told, in their own words.
    const retired = { ...p, reason: 'retired' };
    expect(strip(describe('emote.transfer_cancelled', j({ ...retired, role: 'owner' })).text)).toBe(
      'The request to transfer Pog to Bo was withdrawn. It stays yours; only cyex.tv staff can transfer emotes.',
    );
    expect(strip(describe('emote.transfer_cancelled', j({ ...retired, role: 'editor' })).text)).toBe(
      'Your request to transfer Pog to Bo was withdrawn; only cyex.tv staff can transfer emotes now.',
    );
    expect(strip(describe('emote.transferred', j({ ...p, role: 'to' })).text)).toBe('Staff transferred Pog to your account.');
    expect(strip(describe('emote.transferred', j({ ...p, role: 'editor' })).text)).toBe('Ana accepted the transfer of Pog to Bo.');
    expect(strip(describe('emote.transferred', j({ ...p, role: 'from' })).text)).toBe('Pog was transferred to Bo.');
    expect(describe('emote.transferred', j({ ...p, role: 'from' })).href).toBeNull();
    expect(strip(describe('emote.transfer_declined', j(p)).text)).toBe('Ana declined to transfer Pog to Bo.');
    expect(strip(describe('emote.transfer_cancelled', j(p)).text)).toBe('Bo withdrew the request to transfer Pog.');
  });
  it('missing fields still give a sentence', () => {
    expect(describe('emote.approved', '{}').text).toBe('Your emote was approved.');
    expect(describe('emote.approved', '{}').href).toBeNull();
    expect(describe('cosmetic.granted', '{}').text).toBe('You received a new cosmetic.');
    expect(strip(describe('editor.added', '{}').text)).toBe('Someone added you as an editor on their account.');
    expect(describe('account.api_token_revoked', '{}').text).toBe('Staff revoked the API token they made for you. What still uses it has stopped working.');
    expect(describe('account.uploads_stopped', '{}').text).toBe('Staff stopped you uploading pictures for good. You can still use the ones you have.');
    expect(describe('role.assigned', '{}').text).toBe('Staff gave you a role.');
    expect(describe('event_set.revoked', '{}')).toMatchObject({ text: 'Staff took back an event set of yours. Its emotes no longer show where you chat.', href: null });
    const channel = describe('channel.active_set_changed', j({ platform: 'twitch', channel_id: '../x' }));
    expect(channel.text).toBe('Staff took the set off your Twitch channel. Chat there shows no emotes of a set until you pick another one.');
    expect(channel.href).toBe('/me/settings/dashboard?panel=settings');
  });
  it('malformed payloads and unknown kinds do not throw', () => {
    expect(describe('emote.rejected', '{oops').text).toBe('Your emote was rejected.');
    expect(describe('shop.something', '{}').text).toBe('There’s an update on your account.');
    expect(describe('emote.approved', j({ name: 42, emote_id: { x: 1 } })).text).toBe('Your emote was approved.');
  });
  it('never builds an address from an unsafe ID', () => {
    expect(describe('emote.approved', j({ emote_id: '../admin?x=<script>', name: 'a' })).href).toBeNull();
  });
  it('keeps markup as text and isolates names', () => {
    const l = describe('emote.approved', j({ emote_id: 'E1', name: '<img src=x onerror=alert(1)>' }));
    expect(l.text).toContain('<img src=x onerror=alert(1)>');
    expect(l.text.startsWith('⁨')).toBe(true);
  });
  it('cuts very long names and reasons', () => {
    const l = describe('emote.rejected', j({ name: 'n'.repeat(500), reason: 'r'.repeat(5000) }));
    expect(l.text.length).toBeLessThan(400);
  });
});

suite('badge', () => {
  it('shows nothing at zero, the number up to 99 and 99+ above', () => {
    expect(badge(0)).toBe('');
    expect(badge(-3)).toBe('');
    expect(badge(Number.NaN)).toBe('');
    expect(badge(1)).toBe('1');
    expect(badge(99)).toBe('99');
    expect(badge(100)).toBe('99+');
    expect(badge(120)).toBe('99+');
  });
});

suite('exportFilename', () => {
  it('is cyex-tv-export-<date>.json', () => {
    expect(exportFilename(new Date(2026, 10, 7))).toBe('cyex-tv-export-2026-11-07.json');
    expect(exportFilename(new Date(2027, 0, 31))).toBe('cyex-tv-export-2027-01-31.json');
  });
});

suite('error messages', () => {
  it('maps the delete codes', () => {
    for (const c of ['confirm_mismatch', 'website_only', 'owner_protected', 'restricted']) {
      const m = deleteMessage(new ApiError('raw', c));
      expect(m).not.toBe('raw');
      expect(m.length).toBeGreaterThan(20);
    }
    expect(deleteMessage(new ApiError('server words', 'other'))).toBe('server words');
    expect(deleteMessage(new Error('x'))).toContain('Nothing was deleted');
  });
  it('says rate_limited humanely', () => {
    expect(exportMessage(new ApiError('raw', 'rate_limited'))).toContain('hour');
  });
});

suite('unlinkMessage', () => {
  it('says why a restricted account can’t unlink', () => {
    expect(unlinkMessage(new ApiError('raw', 'restricted'))).toBe('Your account is restricted, so you can’t disconnect a platform right now.');
    expect(unlinkMessage(new ApiError('raw', 'last_identity'))).toMatch(/only connected platform/);
    expect(unlinkMessage(new ApiError('As the API says.', 'other'))).toBe('As the API says.');
    expect(unlinkMessage(new Error('x'))).toContain('Nothing was disconnected');
  });
});
