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
    expect(l.href).toBe('/me/emotes');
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
  it('emote.rejected carries the reason', () => {
    const l = describe('emote.rejected', j({ emote_id: 'E2', name: 'Pog', reason: 'Too blurry.' }));
    expect(strip(l.text)).toBe('Pog was rejected. Reason: Too blurry.');
    expect(l.href).toBe('/me/emotes/E2');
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
  it('cosmetic kinds name the paint or badge', () => {
    expect(strip(describe('cosmetic.granted', j({ kind: 'paint', name: 'Sunrise', reason: 'Thanks' })).text)).toBe(
      'You received the Sunrise paint. Reason: Thanks',
    );
    expect(strip(describe('cosmetic.revoked', j({ kind: 'badge', name: 'Early' })).text)).toBe('The Early badge was removed from your account.');
    expect(describe('cosmetic.granted', j({ kind: 'paint' })).href).toBe('/me/cosmetics');
  });

  it('words the staff instant approval flag both ways', () => {
    expect(describe('account.instant_approval', j({ enabled: true })).text).toMatch(/^Staff gave your account instant approval\./);
    expect(describe('account.instant_approval', j({ enabled: false })).text).toMatch(/^Staff removed instant approval/);
    expect(strip(describe('account.api_token_added', j({ name: 'Chat bot', expires_at: null })).text)).toBe('Staff created an API token for you: Chat bot. Show it once in your account settings.');
    expect(strip(describe('account.avatar_removed', j({ reason: 'Not allowed' })).text)).toBe('Staff removed your profile picture. Your Twitch or Kick picture shows instead. Reason: Not allowed');
    expect(strip(describe('account.offline_screen_removed', j({ reason: 'Not allowed' })).text)).toBe('Staff removed your offline screen. Viewers see the usual offline page instead. Reason: Not allowed');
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
