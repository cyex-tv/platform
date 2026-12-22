// Mock API: site statistics (ADR 0072). As the API: siteStats needs stats.view, siteMoneyStats
// also shop.orders (both the mock's admin mode). A long, seeded history (a little over two years,
// growing, with weekly rhythm and a few launch spikes) so the charts look like the real thing;
// signed-in users and visitors start later, as they do in the API (counted from its first run).
// MOCK_STATS=empty answers a fresh install (only today, nothing counted yet); MOCK_STATS=fail
// fails both reads. siteInsights (the extra statistics) needs stats.view; its numbers start later
// than the rest, as in the API (kept from the first run of the hourly stocks and the counters).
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
  const totals = { accounts: 0, live: 0, channels: 0, sets: 0, slots: 0, twitch: 0, kick: 0, discord: 0, subs: 0, keys: 0, queue: 12 };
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
    // Subscriptions grow slowly; the extra statistics only exist for the counted days.
    const subsNew = Math.round(n(0.35));
    const subsRenewed = Math.round(totals.subs * 0.8 * noise());
    const subsEnded = Math.round(totals.subs * 0.06 * noise());
    totals.subs = Math.max(0, totals.subs + subsNew - subsEnded);
    totals.keys += r() < 0.1 ? 1 : 0;
    totals.queue = Math.max(0, Math.round(totals.queue + (r() - 0.5) * 8));
    const searches = n(60);
    const requests = n(9000);
    const lat = [0.42, 0.3, 0.14, 0.07, 0.04, 0.02, 0.007, 0.002, 0.0008, 0.0002, 0.0001].map((p) => Math.round(requests * p));
    const reviewMedian = Math.round(25 + r() * 80 * (1 + (i % 9 === 0 ? 3 : 0)));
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
      // The extra statistics (siteInsights).
      cohortSize: accountsNew,
      cohortLinked: Math.round(accountsNew * (0.5 + r() * 0.2)),
      cohortEmoted: Math.round(accountsNew * (0.18 + r() * 0.1)),
      cohortBack7: i < 7 ? 0 : Math.round(accountsNew * (0.22 + r() * 0.1)),
      cohortBack30: i < 30 ? 0 : Math.round(accountsNew * (0.34 + r() * 0.1)),
      queuePending: counted ? totals.queue : 0,
      reviewMedianMinutes: counted ? reviewMedian : 0,
      reviewP90Minutes: counted ? Math.round(reviewMedian * (3 + r() * 3)) : 0,
      uploadsFailed: counted ? Math.round(r() * 3 * (1 + spike)) : 0,
      apiKeys: counted ? 18 + totals.keys : 0,
      apiKeysUsed: counted ? 9 + Math.round(totals.keys * 0.6) : 0,
      appSignIns: counted ? n(1.4) : 0,
      webhookDeliveries: counted ? n(220) : 0,
      webhookFailures: counted ? Math.round(n(220) * 0.012 * noise()) : 0,
      rateLimited: counted ? Math.round(n(14) * (r() < 0.08 ? 12 : 1)) : 0,
      wsPeak: counted ? Math.round(totals.accounts * (0.012 + r() * 0.004)) : 0,
      wsAverage: counted ? Math.round(totals.accounts * (0.007 + r() * 0.002)) : 0,
      requests: counted ? requests : 0,
      serverErrors: counted ? Math.round(requests * 0.0004 * (r() < 0.06 ? 25 : 1) * noise()) : 0,
      latencyP95Ms: counted ? [50, 50, 100, 100, 100, 250, 50][Math.floor(r() * 7)] : 0,
      searches: counted ? searches : 0,
      searchesEmpty: counted ? Math.round(searches * (0.08 + r() * 0.05)) : 0,
      channelsTwitch: counted ? Math.round(totals.channels * 0.78) : 0,
      channelsKick: counted ? Math.round(totals.channels * 0.22) : 0,
      activeChannelsTwitch: counted ? Math.round(totals.channels * 0.78 * (0.34 + r() * 0.04)) : 0,
      activeChannelsKick: counted ? Math.round(totals.channels * 0.22 * (0.28 + r() * 0.04)) : 0,
      channelsNewTwitch: Math.round(channelsNew * 0.78),
      channelsNewKick: channelsNew - Math.round(channelsNew * 0.78),
      // Money, read only with shop.orders.
      subscribers: counted ? totals.subs : 0,
      subsNew: counted ? subsNew : 0,
      subsRenewed: counted ? subsRenewed : 0,
      subsEnded: counted ? subsEnded : 0,
      trialsStarted: counted ? Math.round(n(0.5)) : 0,
      trialsConverted: counted ? Math.round(n(0.2)) : 0,
      gifts: counted ? Math.round(n(0.25)) : 0,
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
  // The extra statistics and the subscription numbers.
  cohortSize: 0, cohortLinked: 0, cohortEmoted: 0, cohortBack7: 0, cohortBack30: 0, queuePending: 0, reviewMedianMinutes: 0,
  reviewP90Minutes: 0, uploadsFailed: 0, apiKeys: 0, apiKeysUsed: 0, appSignIns: 0, webhookDeliveries: 0, webhookFailures: 0,
  rateLimited: 0, wsPeak: 0, wsAverage: 0, requests: 0, serverErrors: 0, latencyP95Ms: 0, searches: 0, searchesEmpty: 0,
  channelsTwitch: 0, channelsKick: 0, activeChannelsTwitch: 0, activeChannelsKick: 0, channelsNewTwitch: 0, channelsNewKick: 0,
  subscribers: 0, subsNew: 0, subsRenewed: 0, subsEnded: 0, trialsStarted: 0, trialsConverted: 0, gifts: 0,
});

/** The range's days and as many before (none for all), as the API cuts them. */
function cut(all, asked) {
  const days = Math.min(asked ?? 30, 3660);
  if (days === 0) return { days, current: all, previous: [] };
  const current = all.slice(-days);
  const previous = all.slice(Math.max(0, all.length - 2 * days), all.length - days);
  return { days, current, previous };
}

const INSIGHT_KEYS = [
  'cohortSize', 'cohortLinked', 'cohortEmoted', 'cohortBack7', 'cohortBack30', 'queuePending', 'reviewMedianMinutes',
  'reviewP90Minutes', 'uploadsFailed', 'apiKeys', 'apiKeysUsed', 'appSignIns', 'webhookDeliveries', 'webhookFailures',
  'rateLimited', 'wsPeak', 'wsAverage', 'requests', 'serverErrors', 'latencyP95Ms', 'searches', 'searchesEmpty',
  'channelsTwitch', 'channelsKick', 'activeChannelsTwitch', 'activeChannelsKick', 'channelsNewTwitch', 'channelsNewKick',
];
const MONEY_ONLY = ['subscribers', 'subsNew', 'subsRenewed', 'subsEnded', 'trialsStarted', 'trialsConverted', 'gifts'];
const STAT_KEYS = Object.keys(EMPTY_DAY('')).filter((k) => !INSIGHT_KEYS.includes(k) && !MONEY_ONLY.includes(k));
const statDay = (d) => Object.fromEntries(STAT_KEYS.map((k) => [k, d[k]]));
const insightDay = (d) => ({ day: d.day, ...Object.fromEntries(INSIGHT_KEYS.map((k) => [k, d[k]])) });
const moneyDay = (d) => ({
  day: d.day,
  orders: d.orders,
  subscriptionPayments: d.subscriptionPayments,
  ...Object.fromEntries(MONEY_ONLY.map((k) => [k, d[k] ?? 0])),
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

const MISSES = [
  ['pepe', 41], ['monkaS', 33], ['catjam but red', 24], ['peepo clap', 19], ['widepeepohappy', 17], ['xqc', 14], ['bttv', 13],
  ['kekw gold', 11], ['pog blue', 9], ['copium', 8], ['hasan', 7], ['dankies', 6], ['emote that does not exist', 5],
  ['sadge', 5], ['ez clap', 4], ['omegalul', 4], ['forsen', 3], ['peepoShy', 3], ['ratjam', 2], ['jebaited', 2],
];

function siteInsights(v) {
  const empty = process.env.MOCK_STATS === 'empty';
  const all = empty ? [EMPTY_DAY(dayText(new Date()))] : history();
  const { days, current, previous } = cut(all, v.days);
  const counted = all.length - COUNTED_DAYS;
  const scale = Math.max(1, Math.round(current.length / 30));
  const cosmetic = (names) => names.map((name, i) => ({ id: `0${i}MOCKCOSMETIC${name.length}`.padEnd(26, 'X'), name, shown: Math.round((900 - i * 80) * (0.8 + (i % 3) * 0.1)), owned: Math.round((1500 - i * 110) * 1.2) }));
  return {
    rangeDays: days,
    from: current[0].day,
    to: current[current.length - 1].day,
    since: empty ? null : all[Math.max(0, counted)].day,
    returnsSince: empty ? null : all[Math.max(0, all.length - 100)].day,
    days: current.map(insightDay),
    previousDays: previous.map(insightDay),
    zeroSearches: empty ? [] : MISSES.map(([query, count]) => ({ query, count: count * scale })),
    badges: empty ? [] : cosmetic(['Founder', 'Subscriber', 'Bug hunter', 'Early supporter', 'Translator', 'Emote artist', 'Moderator', 'Birthday', 'Streamer', 'Event 2026']),
    paints: empty ? [] : cosmetic(['Aurora', 'Ember', 'Midnight', 'Mint', 'Rose gold', 'Ocean', 'Glitch', 'Sunset', 'Neon', 'Slate']),
  };
}

export function statsAnswer(q, v, session, admin) {
  const field = (name) => new RegExp(`\\b${name}\\b`).test(q);
  const asks = field('siteStats') || field('siteMoneyStats') || field('siteInsights');
  if (!asks) return null;
  if (!session) return err('Sign in to use this.', 'signed_out');
  if (!admin) return err(field('siteMoneyStats') ? 'Requires stats.view and shop.orders.' : 'Requires stats.view.', 'forbidden');
  if (process.env.MOCK_STATS === 'fail') return err('Something went wrong on our end. Try again.', 'internal');
  const data = {};
  if (field('siteStats')) data.siteStats = siteStats(v);
  if (field('siteMoneyStats')) data.siteMoneyStats = moneyStats(v);
  if (field('siteInsights')) data.siteInsights = siteInsights(v);
  return { data };
}
