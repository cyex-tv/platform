// Notifications in words. The API sends a kind and a JSON payload (as text) with the IDs and
// names the notification is about. Everything here is defensive: a payload that isn't JSON, isn't
// an object or lacks a field still gives a sentence, and the result is plain text for the page to
// print as text (never as HTML). Names from other people go through `iso` so they can't reorder
// the words around them. Pure, so it is tested.
import type { IconName } from '$lib/components/Icon.svelte';
import { clean, count, date, iso } from '$lib/format';
import { badgeName } from '$lib/cosmetics/site-name.svelte';
import { channelPanelHref } from '$lib/channels/panels';
import { PICTURE } from './settings';

/** A season's name from its key: `lunar_new_year` reads "Lunar new year" (the payload has only the key). */
function seasonWord(key: string | null): string {
  const k = (key ?? '').replace(/_+/g, ' ').trim();
  return k ? k[0].toUpperCase() + k.slice(1) : 'seasonal';
}

/** A platform's name from the API's key. */
const platformWord = (key: string | null): string => (key === 'twitch' ? 'Twitch' : key === 'kick' ? 'Kick' : key === 'discord' ? 'Discord' : 'platform');

/** Where your developer apps are. */
const APPS_HREF = '/me/settings/account#apps-h';
/** This month's cosmetics on the subscription page. */
const MONTHLY_HREF = '/me/subscription#monthly-h';

export type Line = {
  icon: IconName;
  /** One sentence. Plain text. */
  text: string;
  /** A page it makes sense to open, or null. */
  href: string | null;
  /** What the row shows instead of the icon: the emote's picture or a person's avatar. Absent: the icon. */
  pic?: NotePic;
  /** A staff message's parts, which rows show in full in place of the sentence. */
  message?: StaffNote;
};

/** What staff wrote to you, from the payload; `from` null: cyex.tv. */
export type StaffNote = { tone: 'INFO' | 'WARNING'; title: string; text: string; from: string | null };

/** Who or what a notification is about, by ID: its picture is looked up (`note-pictures.ts`). */
export type NotePic = { kind: 'emote'; id: string } | { kind: 'person'; id: string };

/** The payload as an object, or an empty one when it isn't JSON or isn't an object. */
export function parsePayload(payload: string | null | undefined): Record<string, unknown> {
  if (typeof payload !== 'string' || !payload) return {};
  try {
    const v: unknown = JSON.parse(payload);
    return v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

/** A non-empty string field, trimmed and cut to a readable length; otherwise null. */
function str(data: Record<string, unknown>, key: string, max = 200): string | null {
  const v = data[key];
  if (typeof v !== 'string') return null;
  const t = v.trim();
  if (!t) return null;
  return t.length > max ? `${t.slice(0, max - 1)}…` : t;
}

/** An ID that is safe to put in an address, or null. */
function id(data: Record<string, unknown>, key: string): string | null {
  const v = data[key];
  return typeof v === 'string' && /^[A-Za-z0-9_-]{1,64}$/.test(v) ? v : null;
}

const noun = (kind: string | null) => (kind === 'badge' ? 'badge' : kind === 'paint' ? 'paint' : 'cosmetic');
/** One approval state from a payload (`pending`, `approved`, `denied`), or null. */
function approval(data: Record<string, unknown>, key: string): 'pending' | 'approved' | 'denied' | null {
  const v = data[key];
  return v === 'pending' || v === 'approved' || v === 'denied' ? v : null;
}
const verdict = { pending: 'pending review', approved: 'approved', denied: 'denied' } as const;
/** "public listing approved, personal use denied", or null when the payload says neither. */
function approvalStates(listing: ReturnType<typeof approval>, personal: ReturnType<typeof approval>): string | null {
  const parts = [listing && `public listing ${verdict[listing]}`, personal && `personal use ${verdict[personal]}`].filter(Boolean);
  return parts.length ? parts.join(', ') : null;
}
/**
 * What went with an editor's place, for the account's owner (`ended` of `editor.changed` and `editor.removed`);
 * each sentence starts with a space. A set that left a channel was the editor's own or a third account's.
 * `set_editors` counts places on single sets, not people: the editor's own, and those they gave.
 */
function endedWith(data: Record<string, unknown>): string {
  const e = data.ended && typeof data.ended === 'object' ? (data.ended as Record<string, unknown>) : {};
  const logins = (Array.isArray(e.channels) ? e.channels : []).filter((c): c is string => typeof c === 'string' && c.trim() !== '').map((c) => iso(c.trim().slice(0, 100)));
  const n = (v: unknown) => (typeof v === 'number' && Number.isInteger(v) && v > 0 ? v : 0);
  const hooks = n(e.webhooks);
  const places = n(e.set_editors);
  return [
    logins.length ? ` No emote set is active on ${logins.join(', ')} now: what was shown there isn’t yours and went too.` : '',
    hooks ? ` ${hooks === 1 ? 'A webhook they set up is' : `${hooks} webhooks they set up are`} off.` : '',
    places ? ` ${places === 1 ? 'One place as editor of a single set ended too, their own or one they gave.' : `${places} places as editor of single sets ended too, their own or ones they gave.`}` : '',
  ].join('');
}
/** `channel.active_set_changed`: with a `reason` that set left the channel, without one staff picked it, or none. */
function channelSet(data: Record<string, unknown>): string {
  const key = str(data, 'platform', 20);
  const login = str(data, 'login', 100);
  const channel = `your ${key === 'twitch' || key === 'kick' ? `${platformWord(key)} ` : ''}channel${login ? ` ${iso(login)}` : ''}`;
  const name = str(data, 'set_name', 100);
  const set = `set${name ? ` ${iso(name)}` : ''}`;
  const reason = str(data, 'reason', 40);
  if (!reason && name) return `Staff picked the ${set} for ${channel}. Chat there shows its emotes until you pick another one.`;
  if (reason === 'set_hidden_later') return `Staff hid the ${set}, so ${channel} can’t go back to it when its set schedule is over. Pick another one for then.`;
  const left =
    reason === 'set_hidden'
      ? `Staff hid the ${set}, and it left ${channel}.`
      : reason === 'editor_removed'
        ? `The ${set} left ${channel}: the editor who put it there can’t pick sets for you any more.`
        : reason
          ? `The ${set} left ${channel}.`
          : `Staff took the set off ${channel}.`;
  return `${left} Chat there shows no emotes of a set until you pick another one.`;
}
const withReason = (sentence: string, reason: string | null) => (reason ? `${sentence} Reason: ${iso(reason)}` : sentence);

/** The picture a notification can show: an emote for the emote kinds, the other person for editor ones. */
export function pictureOf(kind: string, payload: string | null | undefined): NotePic | undefined {
  const d = parsePayload(payload);
  if (kind.startsWith('editor.') || kind === 'set.editor_added') {
    const who = id(d, d.role === 'owner' ? 'editor_id' : 'owner_id');
    return who ? { kind: 'person', id: who } : undefined;
  }
  if (kind === 'subscription.gift_received') {
    const from = d.from && typeof d.from === 'object' ? (d.from as Record<string, unknown>) : null;
    const giver = from ? id(from, 'id') : null;
    return giver ? { kind: 'person', id: giver } : undefined;
  }
  if ((kind.startsWith('emote.') && kind !== 'emote.import_finished') || kind.startsWith('seasonal_link.')) {
    const emote = id(d, 'emote_id');
    return emote ? { kind: 'emote', id: emote } : undefined;
  }
  return undefined;
}

/** What a notification says, which icon it gets, where it leads and what it shows. */
export function describe(kind: string, payload: string | null | undefined): Line {
  const line = describeText(kind, payload);
  const pic = pictureOf(kind, payload);
  return pic ? { ...line, pic } : line;
}

/** What a notification says, which icon it gets and where it leads. Unknown kinds get a neutral line. */
function describeText(kind: string, payload: string | null | undefined): Line {
  const d = parsePayload(payload);
  const name = str(d, 'name', 100);
  const emote = id(d, 'emote_id');
  const reason = str(d, 'reason');
  const who = (key: string) => {
    const n = str(d, key, 100);
    return n ? iso(n) : 'Someone';
  };
  const owner = who('owner_name');
  const editor = who('editor_name');
  const asEditor = d.role !== 'owner';
  const owned = id(d, 'owner_id');

  switch (kind) {
    case 'emote.approved': {
      // Since ADR 0039 the payload also says where the two approvals stand; older ones don't.
      const listing = approval(d, 'public_listing');
      const personal = approval(d, 'personal_use');
      // The first verdict was a denied listing: the emote is an unlisted one now (ADR 0113).
      if (listing === 'denied')
        return { icon: 'eye-off', text: withReason(`${name ? iso(name) : 'Your emote'} ${d.visibility === 'private' ? 'stays private: its public listing was denied.' : 'stays unlisted: its public listing was denied. Anyone with the link can still open it and add it.'}`, reason), href: emote ? `/emotes/${emote}` : null };
      const states = approvalStates(listing, personal);
      const lead = `${name ? iso(name) : 'Your emote'} was approved.`;
      const text = states ? `${lead} ${states[0].toUpperCase()}${states.slice(1)}.` : lead;
      return { icon: 'check', text: withReason(text, personal === 'denied' ? reason : null), href: emote ? `/emotes/${emote}` : null };
    }
    case 'emote.approvals_changed': {
      const listing = approval(d, 'public_listing');
      const personal = approval(d, 'personal_use');
      const states = approvalStates(listing, personal);
      const text = `${name ? iso(name) : 'Your emote'}: ${states ?? 'approvals updated'}.`;
      return { icon: listing === 'denied' || personal === 'denied' ? 'x' : 'check', text: withReason(text, reason), href: emote ? `/emotes/${emote}` : null };
    }
    // Staff changed who sees it (ADR 0024).
    case 'emote.visibility_changed': {
      const now = d.visibility === 'public' || d.visibility === 'unlisted' || d.visibility === 'private' ? `made ${name ? iso(name) : 'one of your emotes'} ${d.visibility}` : `changed who sees ${name ? iso(name) : 'one of your emotes'}`;
      return { icon: 'eye', text: `Staff ${now}.`, href: emote ? `/emotes/${emote}` : null };
    }
    // Staff turned the "Instant approval" flag on or off (ADR 0041, amendment 2).
    case 'account.instant_approval':
      return d.enabled === true
        ? { icon: 'check', text: 'Staff gave your account instant approval. Your uploads are approved without waiting for review, and your upload standing is paused.', href: null }
        : { icon: 'x', text: 'Staff removed instant approval from your account. Your upload standing counts again from where it was.', href: null };
    // Staff removed your custom profile picture (ADR 0051); your Twitch or Kick picture shows.
    case 'account.avatar_removed':
      return { icon: 'image', text: withReason('Staff removed your profile picture. Your Twitch or Kick picture shows instead.', reason), href: null };
    // Staff removed your offline screen (ADR 0093); viewers see the usual offline page.
    case 'account.offline_screen_removed':
      return { icon: 'image', text: withReason('Staff removed your offline screen. Viewers see the usual offline page instead.', reason), href: null };
    // Staff made a long-lasting API token for you (ADR 0091); Settings → Account shows it once.
    case 'account.api_token_added':
      return { icon: 'check', text: `Staff created an API token for you${name ? `: ${iso(name)}` : ''}. Show it once in your account settings.`, href: '/me/settings/account#token-h' };
    case 'account.api_token_revoked':
      return { icon: 'key', text: `Staff revoked the API token they made for you${name ? `: ${iso(name)}` : ''}. What still uses it has stopped working.`, href: '/me/settings/account#token-h' };
    // Staff stopped you uploading one kind of picture, until a day or for good (`until` null).
    case 'account.uploads_stopped': {
      const what = d.what === 'emote' ? 'emotes' : d.what === 'avatar' ? 'profile pictures' : d.what === 'offline_screen' ? 'offline screens' : 'pictures';
      const day = typeof d.until === 'string' ? date(d.until) : '';
      return { icon: 'ban', text: withReason(`Staff stopped you uploading ${what} ${day ? `until ${day}` : 'for good'}. You can still use the ones you have.`, reason), href: d.what === 'emote' ? '/help/account-restricted' : PICTURE };
    }
    // Staff gave you a role or took one (ADR 0010); your own profile shows the ones you hold, hidden ones too.
    case 'role.assigned':
    case 'role.unassigned': {
      const role = str(d, 'role', 100);
      const which = role ? `the role ${iso(role)}` : 'a role';
      return { icon: 'shield', text: kind === 'role.assigned' ? `Staff gave you ${which}.` : `Staff took ${which} from you. What only that role allowed no longer works.`, href: '/me' };
    }
    case 'channel.active_set_changed': {
      const key = str(d, 'platform', 20);
      const channel = id(d, 'channel_id');
      return { icon: 'tv', text: channelSet(d), href: channelPanelHref('settings', (key === 'twitch' || key === 'kick') && channel ? { channel: `${key}:${channel}` } : {}) };
    }
    case 'emote.rejected':
      return {
        icon: 'x',
        text: withReason(`${name ? iso(name) : 'Your emote'} was rejected.`, reason),
        href: emote ? `/emotes/${emote}` : null,
      };
    case 'emote.failed':
      return {
        icon: 'x',
        text: `${name ? iso(name) : 'Your emote'} couldn’t be processed.`,
        href: emote ? `/emotes/${emote}` : null,
      };
    case 'emote.taken_down':
      return {
        icon: 'ban',
        text: withReason(`${name ? iso(name) : 'Your emote'} was taken down.`, reason),
        href: emote ? `/emotes/${emote}` : null,
      };
    case 'editor.added':
      return asEditor
        ? { icon: 'users', text: `${owner} added you as an editor on their account.`, href: owned ? `/users/${owned}` : null }
        : { icon: 'users', text: `${editor} is now an editor on your account.`, href: '/me/settings/editors' };
    case 'editor.changed':
      return asEditor
        ? { icon: 'users', text: `${owner} updated your editor permissions.`, href: owned ? `/users/${owned}` : null }
        : { icon: 'users', text: `${editor}’s permissions on your account were updated.${endedWith(d)}`, href: '/me/settings/editors' };
    case 'editor.removed':
      return asEditor
        ? { icon: 'users', text: `You’re no longer an editor on ${owner}’s account.`, href: null }
        : { icon: 'users', text: `${editor} is no longer an editor on your account.${endedWith(d)}`, href: '/me/settings/editors' };
    // Someone may edit one set now: the owner and the new editor hear of it, whoever added them.
    case 'set.editor_added': {
      const set = str(d, 'set_name', 100);
      const which = set ? `the set ${iso(set)}` : 'a set';
      const setId = id(d, 'set_id');
      const href = setId ? `/sets/${setId}` : null;
      return asEditor
        ? { icon: 'users', text: `You can edit ${which} of ${owner} now.`, href }
        : { icon: 'users', text: `${who('actor_name')} made ${editor} an editor of ${which}.`, href };
    }
    // A way into the account came or went.
    case 'account.identity_linked':
    case 'account.identity_unlinked': {
      const platform = platformWord(str(d, 'platform', 20));
      const login = str(d, 'login', 100);
      const what = login ? `The ${platform} account ${iso(login)}` : `A ${platform} account`;
      return kind === 'account.identity_linked'
        ? { icon: 'key', text: `${what} was linked and can sign in here now. If this wasn’t you, unlink it and sign out everywhere.`, href: '/me/settings/account' }
        : { icon: 'key', text: `${what} was unlinked. Every other session was signed out.`, href: '/me/settings/account' };
    }
    // Editors can't ask for a transfer any more (ADR 0014, amendment 2026/11/22): an old request
    // reads as what happened, with nothing to answer; the emote stayed with its owner.
    case 'emote.transfer_requested': {
      const what = name ? iso(name) : 'your emote';
      return {
        icon: 'arrow-right',
        text: `${who('actor_name')} requested to transfer ${what} to ${id(d, 'to_id') && id(d, 'to_id') === id(d, 'actor_id') ? 'themselves' : who('to_name')}. Transfer requests are no longer supported; only cyex.tv staff can transfer emotes.`,
        href: emote ? `/emotes/${emote}` : null,
      };
    }
    case 'emote.transferred': {
      const what = name ? iso(name) : 'An emote';
      const role = str(d, 'role', 10);
      // Staff move emotes now (ADR 0039); older ones were accepted requests (role 'editor').
      const text =
        role === 'to'
          ? `Staff transferred ${what} to your account.`
          : role === 'editor'
            ? `${who('from_name')} accepted the transfer of ${what} to ${who('to_name')}.`
            : `${what} was transferred to ${who('to_name')}.`;
      return { icon: 'arrow-right', text, href: emote && role !== 'from' ? `/emotes/${emote}` : null };
    }
    case 'emote.import_finished': {
      const from = { '7tv': '7TV', bttv: 'BTTV', ffz: 'FFZ' }[str(d, 'provider', 10) ?? ''] ?? 'another site';
      const count = (key: string) => {
        const v = d[key];
        return typeof v === 'number' && Number.isFinite(v) && v >= 0 ? Math.floor(v) : 0;
      };
      const n = count('imported');
      const missed = count('skipped') + count('failed');
      const text =
        `Your import from ${from} is done: ${n === 1 ? '1 emote' : `${n} emotes`} came in.` +
        (missed ? ` ${missed === 1 ? '1 was' : `${missed} were`} left out.` : '');
      return { icon: 'check', text, href: '/me' };
    }
    case 'emote.merged': {
      const src = str(d, 'source_name', 100);
      const tgt = str(d, 'target_name', 100);
      const s = src ? iso(src) : 'An emote';
      const t = tgt ? iso(tgt) : 'another emote';
      const role = str(d, 'role', 10);
      const text =
        role === 'source'
          ? `${s} was merged into ${t}. Its page and links now redirect there.`
          : role === 'target'
            ? `${s} was merged into your emote ${t}. Sets using it now use yours.`
            : `${s} was merged into ${t}.`;
      return { icon: 'arrow-right', text, href: emote ? `/emotes/${emote}` : null };
    }
    case 'emote.restored': {
      const n = typeof d.sets === 'number' && Number.isFinite(d.sets) && d.sets > 0 ? Math.floor(d.sets) : 0;
      const text = `Staff restored ${name ? iso(name) : 'your deleted emote'}${n ? `. It is back in ${n === 1 ? '1 set' : `${n} sets`}` : ''}.`;
      return { icon: 'check', text, href: emote ? `/emotes/${emote}` : null };
    }
    case 'emote.transfer_declined':
      return {
        icon: 'x',
        text: `${who('from_name')} declined to transfer ${name ? iso(name) : 'their emote'} to ${who('to_name')}.`,
        href: emote ? `/emotes/${emote}` : null,
      };
    case 'emote.transfer_cancelled':
      if (str(d, 'reason', 20) === 'retired') {
        const what = name ? iso(name) : 'an emote';
        return str(d, 'role', 10) === 'editor'
          ? { icon: 'x', text: `Your request to transfer ${what} to ${who('to_name')} was withdrawn; only cyex.tv staff can transfer emotes now.`, href: null }
          : { icon: 'x', text: `The request to transfer ${what} to ${who('to_name')} was withdrawn. It stays yours; only cyex.tv staff can transfer emotes.`, href: emote ? `/emotes/${emote}` : null };
      }
      return {
        icon: 'x',
        text: `${who('actor_name')} withdrew the request to transfer ${name ? iso(name) : 'your emote'}.`,
        href: emote ? `/emotes/${emote}` : null,
      };
    // A seasonal link you suggested or uploaded (you may not own the version: "the emote") (ADR 0063) was decided. The payload has the
    // version's ID and name and the season's key; rejecting removes only the link and never
    // costs standing (owner rule, 2026/12/09).
    case 'seasonal_link.approved':
      return {
        icon: 'calendar',
        text: `${name ? iso(name) : 'The emote you linked'} is now the ${seasonWord(str(d, 'season', 40))} version of its original.`,
        href: emote ? `/emotes/${emote}?tab=seasonal` : null,
      };
    case 'seasonal_link.rejected':
      return {
        icon: 'x',
        text: withReason(
          `The ${seasonWord(str(d, 'season', 40))} link for ${name ? iso(name) : 'the emote'} was rejected. The emote itself is unaffected, and your upload standing doesn’t change.`,
          reason,
        ),
        href: emote ? `/emotes/${emote}` : null,
      };
    case 'cosmetic.granted': {
      // From your subscription (ADR 0050): one notification for the whole bundle. Month 0 is the every-subscriber one.
      const reward = d.via === 'subscriber_reward';
      const href = reward ? MONTHLY_HREF : '/me/cosmetics';
      if (reward && Array.isArray(d.items) && d.items.length > 1) {
        const months = typeof d.months === 'number' && Number.isInteger(d.months) && d.months > 0 ? d.months : 0;
        return { icon: 'brush', text: months ? `Your cosmetics for ${count(months)} ${months === 1 ? 'month' : 'months'} of subscription are here.` : 'Your new monthly cosmetics are here.', href };
      }
      const n = noun(str(d, 'kind', 20));
      const called = name && n === 'badge' ? badgeName({ id: str(d, 'cosmetic_id', 40), name }) : name;
      return { icon: 'brush', text: withReason(`You received ${called ? `the ${iso(called)} ${n}` : `a new ${n}`}.`, reason), href };
    }
    case 'cosmetic.revoked': {
      const n = noun(str(d, 'kind', 20));
      const called = name && n === 'badge' ? badgeName({ id: str(d, 'cosmetic_id', 40), name }) : name;
      return { icon: 'brush', text: withReason(`${called ? `The ${iso(called)} ${n}` : `A ${n}`} was removed from your account.`, reason), href: '/me/cosmetics' };
    }
    case 'account.cosmetics_changed':
      return { icon: 'brush', text: 'Staff changed the badge, paint or name font your account shows.', href: '/me/cosmetics' };
    case 'order.sold_out':
      return { icon: 'x', text: `${name ? iso(name) : 'An item'} had sold out before your payment arrived. Its price is on its way back to you.`, href: '/me/settings/billing' };
    case 'subscription.gift_received': {
      // `from` is null for an anonymous gift: the sentence never names anyone then.
      const from = d.from && typeof d.from === 'object' ? (d.from as Record<string, unknown>) : null;
      const giver = from ? str(from, 'display_name', 100) : null;
      const length = String(d.kind).toLowerCase() === 'year' ? '1 year' : '1 month';
      const ends = typeof d.ends_at === 'string' && date(d.ends_at) ? ` Runs until ${date(d.ends_at)}.` : '';
      return {
        icon: 'gift',
        text: `${giver ? `${iso(giver)} gifted you` : 'Someone gifted you'} ${length}.${ends}`,
        href: '/me/subscription',
      };
    }
    case 'subscription.gift_revoked': {
      const length = String(d.kind).toLowerCase() === 'year' ? '1 year' : '1 month';
      return { icon: 'gift', text: `A gifted subscription (${length}) was taken back after a refund.`, href: '/me/subscription' };
    }
    case 'subscription.days_added': {
      const n = typeof d.days === 'number' && d.days > 0 ? d.days : 0;
      const ends = typeof d.ends_at === 'string' && date(d.ends_at) ? ` Everything you have runs until ${date(d.ends_at)}.` : '';
      const days = n ? `${count(n)} ${n === 1 ? 'day' : 'days'} of subscription` : 'subscription days';
      return {
        icon: d.gift === true ? 'gift' : 'calendar',
        text: `${name ? `${iso(name)} gave you ${days}` : `You got ${days}`}.${ends}`,
        href: '/me/subscription',
      };
    }
    case 'subscription.days_removed': {
      const n = typeof d.days === 'number' && d.days > 0 ? d.days : 0;
      return { icon: 'calendar', text: `${n ? `${count(n)} subscription ${n === 1 ? 'day was' : 'days were'}` : 'Subscription days were'} taken back after a refund.`, href: '/me/subscription' };
    }
    case 'event_set.earned': {
      const title = str(d, 'title', 64);
      const slug = str(d, 'slug', 48);
      return { icon: 'sparkles', text: `You earned the event set${title ? ` from ${iso(title)}` : ''}. Its emotes now show wherever you chat.`, href: slug ? `/events/${encodeURIComponent(slug)}` : null };
    }
    case 'event_set.revoked': {
      const title = str(d, 'title', 64);
      const slug = str(d, 'slug', 48);
      return { icon: 'sparkles', text: withReason(`Staff took back ${title ? `the event set from ${iso(title)}` : 'an event set of yours'}. Its emotes no longer show where you chat.`, reason), href: slug ? `/events/${encodeURIComponent(slug)}` : null };
    }
    case 'webhook.disabled': {
      const login = str(d, 'login', 64);
      const why =
        d.reason === 'editor_removed'
          ? 'because the editor who set it up can’t manage the channel any more. If you still need it, turn it back on.'
          : 'after too many failed deliveries. Fix your endpoint, then turn it back on.';
      return { icon: 'x', text: `A webhook for ${login ? iso(login) : 'your channel'} was turned off ${why}`, href: channelPanelHref('settings') };
    }
    // Staff revoked, restored or changed the scopes of a developer app of yours (ADR 0100).
    case 'developer_app.revoked':
      return { icon: 'ban', text: withReason(`Staff revoked your app${name ? ` ${iso(name)}` : ''}. Nobody can sign in with it.`, reason), href: APPS_HREF };
    case 'developer_app.restored':
      return { icon: 'check', text: `Staff restored your app${name ? ` ${iso(name)}` : ''}. People have to sign in with it again.`, href: APPS_HREF };
    case 'developer_app.scopes_changed': {
      const list = (key: string) => (Array.isArray(d[key]) ? (d[key] as unknown[]).filter((s): s is string => typeof s === 'string' && /^[a-z_.]{1,64}$/.test(s)) : []);
      const said = [['Removed', list('removed')], ['Added', list('added')]].filter(([, s]) => s.length).map(([w, s]) => `${w}: ${(s as string[]).join(', ')}.`);
      return { icon: 'key', text: [`Staff changed what your app${name ? ` ${iso(name)}` : ''} may do.`, ...said].join(' '), href: APPS_HREF };
    }
    case 'site.announcement': {
      // Staff's message to every inbox (ADR 0075): its title, then its text; a path on cyex.tv opens.
      const title = str(d, 'title', 80);
      const body = str(d, 'details', 160) ?? str(d, 'text', 200);
      const link = str(d, 'link_url', 500);
      return {
        icon: 'message-square',
        text: title && body ? `${iso(title)}: ${iso(body.replace(/\s+/g, ' '))}` : iso(title ?? body ?? 'News from cyex.tv.'),
        href: link && link.startsWith('/') && !link.startsWith('//') && !link.startsWith('/\\') ? link : null,
      };
    }
    case 'staff.message': {
      // Staff wrote to you (ADR 0123). The sentence is the title alone (toasts); rows show `message`.
      const title = str(d, 'title', 160) ?? 'A message from cyex.tv staff';
      const tone = d.tone === 'warning' ? ('WARNING' as const) : ('INFO' as const);
      const message = { tone, title: clean(title), text: str(d, 'text', 2000) ?? '', from: str(d, 'from_name', 100) };
      return { icon: tone === 'WARNING' ? 'flag' : 'message-square', text: iso(title), href: null, message };
    }
    default:
      return { icon: 'bell', text: 'There’s an update on your account.', href: null };
  }
}

/** How long ago, as short as it gets for a narrow column: `now`, `5m`, `2h`, `3d`, `6w`, `2y`; '' if invalid. */
export function shortAgo(iso: string, now = Date.now()): string {
  const t = new Date(iso).getTime();
  if (Number.isNaN(t)) return '';
  const mins = Math.floor(Math.max(0, now - t) / 60_000);
  if (mins < 1) return 'now';
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d`;
  if (days < 365) return `${Math.floor(days / 7)}w`;
  return `${Math.floor(days / 365)}y`;
}

/**
 * A list (newest first) split into Today and Earlier, by the reader's calendar day. The labels
 * only show when there is something in both; otherwise it is one unlabelled group.
 */
export function byDay<T extends { createdAt: string }>(items: readonly T[], now = Date.now()): { label: string | null; items: T[] }[] {
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  const today: T[] = [];
  const earlier: T[] = [];
  for (const n of items) (new Date(n.createdAt).getTime() >= start.getTime() ? today : earlier).push(n);
  if (today.length && earlier.length) return [{ label: 'Today', items: today }, { label: 'Earlier', items: earlier }];
  return items.length ? [{ label: null, items: [...items] }] : [];
}

/** The badge on the bell: nothing at 0, the number up to 99, then `99+`. */
export function badge(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '';
  return n > 99 ? '99+' : String(Math.trunc(n));
}
