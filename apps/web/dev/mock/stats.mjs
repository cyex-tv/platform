// Mock API: site statistics (ADR 0072). As the API: siteStats needs stats.view, siteMoneyStats
// also shop.orders (both the mock's admin mode). A long, seeded history (a little over two years,
// growing, with weekly rhythm and a few launch spikes) so the charts look like the real thing;
// signed-in users and visitors start later, as they do in the API (counted from its first run).
// MOCK_STATS=empty answers a fresh install (only today, nothing counted yet); MOCK_STATS=fail
// fails both reads.
import { ALL, DAY } from './emotes.mjs';

const err = (message, code) => ({ data: null, errors: [{ message, extensions: { code } }] });

const HISTORY_DAYS = 780;
const COUNTED_DAYS = 150; // signed-in users and visitors
const pad = (n) => String(n).padStart(2, '0');
const dayText = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

// A small seeded random, so every restart draws the same history.
function rng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function build() {
  const r = rng(72);
  const today = new Date();
  today.setHours(12, 0, 0, 0);
  const days = [];
  const totals = { accounts: 0, live: 0, channels: 0, sets: 0, slots: 0, twitch: 0, kick: 0, discord: 0 };
  for (let i = HISTORY_DAYS - 1; i >= 0; i--) {
    const d = new Date(today.getTime() - i * DAY);
    const age = HISTORY_DAYS - i; // 1 … HISTORY_DAYS
    const growth = 1 + age / 90 + (age / 260) ** 2;
    const weekend = [0, 6].includes(d.getDay()) ? 1.25 : 1;
    // A few launches: a sharp day and a slow tail.
    const spike = [210, 455, 640].reduce((m, at) => m + (age >= at ? 2.4 * Math.exp(-(age - at) / 9) : 0), 0);
    const noise = () => 0.75 + r() * 0.5;
    const n = (base) => Math.max(0, Math.round(base * growth * weekend * (1 + spike) * noise()));
    const accountsNew = n(6);
    const kick = Math.round(accountsNew * (0.18 + Math.min(0.12, age / 6000)) * noise());
    const discord = Math.round(accountsNew * 0.06 * noise());
    const twitch = Math.max(0, accountsNew - kick - discord) + n(0.4);
    const uploaded = n(9);
    const imported = Math.round(uploaded * 0.22 * noise());
    const rejected = Math.round(uploaded * 0.09 * noise());
    const approved = Math.max(0, uploaded - rejected - Math.round(r() * 3));
    const setAdds = n(55);
    const setRemoves = Math.round(setAdds * 0.38 * noise());
    const channelAdds = Math.round(setAdds * 0.47 * noise());
    const channelRemoves = Math.round(channelAdds * 0.36 * noise());
    const channelsNew = Math.round(accountsNew * 0.42 * noise());
    const setsNew = Math.round(accountsNew * 0.7 * noise()) + n(0.5);
    totals.accounts += accountsNew;
    totals.live += Math.max(0, approved - Math.round(r() * 1.4));
    totals.channels += channelsNew;
    totals.sets += setsNew;
    totals.slots += setAdds - setRemoves;
    totals.twitch += twitch;
    totals.kick += kick;
    totals.discord += discord;
    const counted = i < COUNTED_DAYS;
    days.push({
      day: dayText(d),
      accountsNew,
      accountsTotal: totals.accounts,
      linksTwitch: twitch,
      linksKick: kick,
      linksDiscord: discord,
      identitiesTwitch: totals.twitch,
      identitiesKick: totals.kick,
      identitiesDiscord: totals.discord,
      activeAccounts: counted ? Math.round(totals.accounts * (0.085 + r() * 0.02) * (weekend > 1 ? 1.12 : 1)) : 0,
      visitors: counted ? Math.round(totals.accounts * (0.34 + r() * 0.09) * (weekend > 1 ? 1.2 : 1) * (1 + spike * 0.6)) : 0,
      emotesUploaded: uploaded,
      emotesImported: imported,
      emotesApproved: approved,
      emotesRejected: rejected,
      emotesLive: totals.live,
      setAdds,
      setRemoves,
      slotsTotal: totals.slots,
      channelAdds,
      channelRemoves,
      channelsNew,
      channelsTotal: totals.channels,
      setsNew,
      setsTotal: totals.sets,
      reportsNew: Math.round(n(0.6) * (r() < 0.2 ? 3 : 1)),
      // Money, read only with shop.orders.
      orders: n(0.5),
      subscriptionPayments: n(0.9),
      revenueEur: 0,
      revenueUsd: 0,
    });
    const last = days[days.length - 1];
    last.revenueEur = last.orders * 299 + last.subscriptionPayments * 399 + Math.round(r() * 200);
    last.revenueUsd = r() < 0.35 ? Math.round((1 + r() * 3)) * 349 : 0;
  }
  return days;
}

let HISTORY = null;
const history = () => (HISTORY ??= build());

const EMPTY_DAY = (day) => ({
  day, accountsNew: 0, accountsTotal: 0, linksTwitch: 0, linksKick: 0, linksDiscord: 0, identitiesTwitch: 0, identitiesKick: 0,
  identitiesDiscord: 0, activeAccounts: 0, visitors: 0, emotesUploaded: 0, emotesImported: 0, emotesApproved: 0, emotesRejected: 0,
  emotesLive: 0, setAdds: 0, setRemoves: 0, slotsTotal: 0, channelAdds: 0, channelRemoves: 0, channelsNew: 0, channelsTotal: 0,
  setsNew: 0, setsTotal: 0, reportsNew: 0,
});

/** The range's days and as many before (none for all), as the API cuts them. */
function cut(all, asked) {
  const days = Math.min(asked ?? 30, 3660);
  if (days === 0) return { days, current: all, previous: [] };
  const current = all.slice(-days);
  const previous = all.slice(Math.max(0, all.length - 2 * days), all.length - days);
  return { days, current, previous };
}

const STAT_KEYS = Object.keys(EMPTY_DAY(''));
const statDay = (d) => Object.fromEntries(STAT_KEYS.map((k) => [k, d[k]]));
const moneyDay = (d) => ({
  day: d.day,
  orders: d.orders,
  subscriptionPayments: d.subscriptionPayments,
  revenue: [
    { currency: 'EUR', cents: d.revenueEur },
    { currency: 'USD', cents: d.revenueUsd },
  ].filter((a) => a.cents > 0),
});

const emoteOut = (e) => ({ ...e });

function siteStats(v) {
  const empty = process.env.MOCK_STATS === 'empty';
  const all = empty ? [EMPTY_DAY(dayText(new Date()))] : history();
  const { days, current, previous } = cut(all, v.days);
  const counted = all.length - COUNTED_DAYS;
  const ranked = [...ALL].sort((a, b) => b.channelCount - a.channelCount || a.id.localeCompare(b.id)).slice(0, 20);
  const pick = rng(days + 1);
  const added = [...ALL].sort(() => pick() - 0.5).slice(0, 10);
  const scale = Math.max(1, Math.round(current.length / 7));
  return {
    rangeDays: days,
    from: current[0].day,
    to: current[current.length - 1].day,
    updatedAt: empty ? null : new Date(Date.now() - 4 * 60_000).toISOString(),
    activeSince: empty ? null : all[Math.max(0, counted)].day,
    visitorsSince: empty ? null : all[Math.max(0, counted)].day,
    days: current.map(statDay),
    previousDays: previous.map(statDay),
    topEmotes: empty ? [] : ranked.map((e, i) => ({ emote: emoteOut(e), channels: e.channelCount, sets: Math.round(e.channelCount * 1.6 + 40 - i) })),
    mostAdded: empty ? [] : added
      .map((e, i) => ({ emote: emoteOut(e), channelsAdded: Math.round((60 - i * 5) * scale * (0.8 + pick() * 0.4)), channelsRemoved: Math.round((9 - i * 0.6) * scale * pick()) }))
      .sort((a, b) => b.channelsAdded - a.channelsAdded),
  };
}

function moneyStats(v) {
  const empty = process.env.MOCK_STATS === 'empty';
  const all = empty ? [{ day: dayText(new Date()), orders: 0, subscriptionPayments: 0, revenueEur: 0, revenueUsd: 0 }] : history();
  const { days, current, previous } = cut(all, v.days);
  return { rangeDays: days, from: current[0].day, to: current[current.length - 1].day, days: current.map(moneyDay), previousDays: previous.map(moneyDay) };
}

export function statsAnswer(q, v, session, admin) {
  const field = (name) => new RegExp(`\\b${name}\\b`).test(q);
  const asks = field('siteStats') || field('siteMoneyStats');
  if (!asks) return null;
  if (!session) return err('Sign in to use this.', 'signed_out');
  if (!admin) return err(field('siteMoneyStats') ? 'Requires stats.view and shop.orders.' : 'Requires stats.view.', 'forbidden');
  if (process.env.MOCK_STATS === 'fail') return err('Something went wrong on our end. Try again.', 'internal');
  const data = {};
  if (field('siteStats')) data.siteStats = siteStats(v);
  if (field('siteMoneyStats')) data.siteMoneyStats = moneyStats(v);
  return { data };
}
