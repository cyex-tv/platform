<script lang="ts">
  // An account at a glance, the first tab of the staff account page: standing (restrictions and
  // time left), roles, linked platforms, when they joined, upload standing, how much there is
  // (uploads, sets, reports about them, staff notes) and when they were last seen, each with a link
  // into the tab that has the detail. Every figure loads on its own and only for what the viewer
  // may see, so one that fails or isn't allowed just leaves its row out.
  import { onMount } from 'svelte';
  import { fetchWith, gql } from '$lib/api';
  import FactRows from '$lib/components/FactRows.svelte';
  import { count, date, dateTime, iso } from '$lib/format';
  import { ACCOUNT_EMOTES, ACCOUNT_REPORTS, ACCOUNT_SESSIONS, ACCOUNT_SETS, STAFF_NOTES } from '$lib/queries';
  import { platformName } from '$lib/shell/account';
  import AccountKarma from './AccountKarma.svelte';
  import Box from './ui/Box.svelte';
  import { HOLDS, holdOn, holdUntil, timeLeft } from './restrictions';
  import type { Status } from './Restrictions.svelte';

  type Props = {
    accountId: string;
    createdAt: string;
    identities: { platform: string; platformUserId: string; displayName: string }[];
    status: Status | null;
    roles: { id: string; name: string }[];
    /** The link to a tab of this page. */
    href: (tab: string) => string;
    /** Which tabs this viewer has. */
    tabs: string[];
    can: { uploads: boolean; reports: boolean; notes: boolean; sessions: boolean; karma: boolean };
  };
  let { accountId, createdAt, identities, status, roles, href, tabs, can: may }: Props = $props();

  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  type Figures = { uploads?: number; sets?: number; reports?: number; notes?: number; lastSeen?: string | null };
  let figures = $state<Figures>({});
  let seq = 0;

  // Each one on its own: a failure leaves that row out and nothing else. A new account or leaving
  // the page cancels what is still loading.
  $effect(() => {
    const id = accountId;
    const mine = ++seq;
    const ctl = new AbortController();
    const f = fetchWith(ctl.signal);
    figures = {};
    const put = (f: Figures) => mine === seq && (figures = { ...figures, ...f });
    if (may.uploads) gql(ACCOUNT_EMOTES, { accountId: id, perPage: 1 }, f).then((r) => put({ uploads: r.accountEmotes.total }), () => {});
    if (tabs.includes('content')) gql(ACCOUNT_SETS, { accountId: id }, f).then((r) => put({ sets: r.accountSets.length }), () => {});
    if (may.reports) gql(ACCOUNT_REPORTS, { accountId: id }, f).then((r) => put({ reports: r.accountReports.about.length }), () => {});
    if (may.notes) gql(STAFF_NOTES, { accountId: id }, f).then((r) => put({ notes: r.staffNotes.length }), () => {});
    if (may.sessions) {
      gql(ACCOUNT_SESSIONS, { accountId: id }, f).then((r) => {
        const last = r.accountSessions.map((s) => s.lastSeenAt).sort().at(-1) ?? null;
        put({ lastSeen: last });
      }, () => {});
    }
    return () => {
      seq++;
      ctl.abort();
    };
  });

  const held = $derived(
    status
      ? HOLDS.flatMap((h) => {
          const end = holdUntil(status, h.kind);
          return holdOn(status, h.kind) ? [{ label: h.label, left: end ? `ends in ${timeLeft(Date.parse(end) - now)}` : 'permanent' }] : [];
        })
      : [],
  );
  const lastSeen = $derived(figures.lastSeen);
  const link = (tab: string) => (tabs.includes(tab) ? href(tab) : undefined);
  const num = (n: number | undefined) => (n === undefined ? [] : [n]);
</script>

<Box title="Standing">
  <FactRows label="Standing" items={[
    ...(status ? [{ label: 'Status', value: held.length ? 'Restricted' : 'Active', tone: held.length ? 'warn' as const : 'ok' as const, href: link('moderation') }] : []),
    ...held.map((h) => ({ label: h.label, value: h.left, tone: 'warn' as const })),
    { label: 'Roles', value: roles.length ? roles.map((r) => iso(r.name)).join(', ') : 'None', href: link('roles') },
    ...identities.map((i) => ({ label: platformName(i.platform) ?? i.platform, value: i.displayName })),
    ...(createdAt ? [{ label: 'Joined', value: date(createdAt), mono: true }] : []),
    ...(may.sessions && lastSeen !== undefined ? [{ label: 'Last seen', value: lastSeen ? dateTime(lastSeen) : 'No active sessions', mono: !!lastSeen, href: link('moderation') }] : []),
  ]} />
</Box>

{#if may.karma}<AccountKarma {accountId} resetHref={tabs.includes('moderation') ? href('moderation') : null} />{/if}

<Box title="Counts">
  <FactRows label="Counts" items={[
    ...num(figures.uploads).map((n) => ({ label: 'Uploads', value: count(n), mono: true, href: link('content') })),
    ...num(figures.sets).map((n) => ({ label: 'Emote sets', value: count(n), mono: true, href: link('content') })),
    ...num(figures.reports).map((n) => ({ label: 'Reports about them', value: count(n), mono: true, href: link('content') })),
    ...num(figures.notes).map((n) => ({ label: 'Staff notes', value: count(n), mono: true, href: link('moderation') })),
  ]} />
</Box>
