<script lang="ts">
  // The Seasonal tab of review (ADR 0063, seasonal.review): links that make one emote the seasonal
  // version of another, each reviewed apart from the emotes. Four sections with their counts:
  // Pending (no approval yet), Second approval (a low score, one approval in), Reported (pulled
  // until a moderator keeps or pulls it) and Decided. The queue sits beside the focus view (above
  // it on narrow windows): the pair side by side, the similarity, the facts, the family, and the
  // verdict bar. Keys (lib/admin/seasonal/keys.ts): J and K (and the arrows) move, A approves (keeps
  // a reported link), R rejects (pulls one) after an optional reason. A verdict is sent at once;
  // the link leaves the section when it no longer belongs there and the next one is up.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { tick, untrack } from 'svelte';
  import { gql } from '$lib/api';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import KeyHints from '$lib/admin/review/KeyHints.svelte';
  import ReasonPicker from '$lib/admin/review/ReasonPicker.svelte';
  import { TYPING } from '$lib/admin/review-keys';
  import ChangeLinkDialog from '$lib/admin/seasonal/ChangeLinkDialog.svelte';
  import LinkFocus from '$lib/admin/seasonal/LinkFocus.svelte';
  import LinkQueue from '$lib/admin/seasonal/LinkQueue.svelte';
  import { loadSeasonalCounts, seasonal } from '$lib/admin/seasonal/counts.svelte';
  import { SEASONAL_KEYS, seasonalHints, seasonalKey, type Verdict } from '$lib/admin/seasonal/keys';
  import { apiSection, belongs, codeOf, isReported, SECTIONS, sectionOf, seasonalMessage, verdictOpen, waiting, type Link, type Section } from '$lib/admin/seasonal/links';
  import IconButton from '$lib/components/IconButton.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { popoverOpen } from '$lib/components/popover-open';
  import { clean, count } from '$lib/format';
  import type { EmoteFamilyFieldsFragment, SeasonFieldsFragment } from '$lib/gql/graphql';
  import { ACCOUNT_PROFILE, APPROVE_SEASONAL_LINK, KEEP_SEASONAL_LINK, REJECT_SEASONAL_LINK, SEASONAL_LINK, SEASONAL_QUEUE, SEASONS } from '$lib/queries';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can, session } from '$lib/tool/session.svelte';

  const PER_PAGE = 50;
  const allowed = can('seasonal.review');
  const me = $derived(session.me?.id ?? null);
  const myName = $derived.by(() => {
    const ids = session.me?.identities ?? [];
    return (ids.find((i) => i.platform === session.me?.displayPlatform) ?? ids[0])?.displayName ?? null;
  });

  // The address holds the section and the page.
  const p = $derived(page.url.searchParams);
  const section = $derived<Section>(sectionOf(p.get('section')));
  const pageNo = $derived(Math.max(1, Number(p.get('page')) || 1));
  function go(next: Record<string, string | null>) {
    const q = new URLSearchParams(page.url.searchParams);
    for (const [k, v] of Object.entries(next)) if (v) q.set(k, v); else q.delete(k);
    if (!('page' in next)) q.delete('page');
    const s = q.toString();
    return goto(s ? `?${s}` : '?', { keepFocus: true, noScroll: true });
  }

  const L = loader(async ({ fetch }) => {
    if (!allowed) return null;
    return (await gql(SEASONAL_QUEUE, { section: apiSection(section), page: pageNo, perPage: PER_PAGE }, fetch)).seasonalQueue;
  });
  const items = $derived<Link[]>(L.data?.items ?? []);
  const total = $derived(L.data?.total ?? 0);
  const pages = $derived(Math.max(1, Math.ceil(total / PER_PAGE)));

  $effect(() => {
    if (allowed) void loadSeasonalCounts();
  });
  const counts = $derived(seasonal.counts);
  const TABS = $derived(SECTIONS.map((s) => ({ value: s.value, label: s.count && counts ? `${s.label} ${count(counts[s.count])}` : s.label })));

  // The seasons, for Change (retired ones too: a link may be in one).
  let seasons = $state<SeasonFieldsFragment[]>([]);
  $effect(() => {
    if (allowed) gql(SEASONS, { includeRetired: true }).then((r) => (seasons = r.seasons)).catch(() => {});
  });

  // The link shown.
  let cur = $state<string | null>(null);
  let openAfterLoad: 'first' | 'last' | null = null;
  const at = $derived(Math.max(0, items.findIndex((l) => l.id === cur)));
  const current = $derived(items.find((l) => l.id === cur) ?? null);
  const place = $derived((pageNo - 1) * PER_PAGE + at + 1);
  const hasPrev = $derived(at > 0 || pageNo > 1);
  const hasNext = $derived(at < items.length - 1 || pageNo < pages);
  $effect(() => {
    if (!L.data) return;
    const list = items;
    untrack(() => {
      if (openAfterLoad && list.length) {
        cur = (openAfterLoad === 'first' ? list[0] : list[list.length - 1]).id;
        openAfterLoad = null;
      } else if (!list.some((l) => l.id === cur)) cur = list[0]?.id ?? null;
    });
  });

  // Its family and reports, and the age of the version's uploader.
  const D = loader(async ({ fetch }) => (cur ? (await gql(SEASONAL_LINK, { id: cur }, fetch)).seasonalLink : null));
  const detail = $derived(D.data && D.data.link.id === cur ? D.data : null);
  // A fresher copy of the link (after a family change, say) replaces the queue's.
  $effect(() => {
    const fresh = detail?.link;
    if (!fresh) return;
    untrack(() => {
      const q = L.data;
      if (q && q.items.some((l) => l.id === fresh.id && l !== fresh)) L.set({ ...q, items: q.items.map((l) => (l.id === fresh.id ? fresh : l)) });
    });
  });
  let ownerSince = $state<{ id: string; at: string } | null>(null);
  const ownerId = $derived(current?.version?.owner?.id ?? null);
  $effect(() => {
    const id = ownerId;
    if (!id || ownerSince?.id === id) return;
    gql(ACCOUNT_PROFILE, { accountId: id })
      .then((r) => r.accountProfile && id === ownerId && (ownerSince = { id, at: r.accountProfile.createdAt }))
      .catch(() => {});
  });

  $effect(() => registerShortcuts(SEASONAL_KEYS));

  function move(delta: 1 | -1) {
    const i = at + delta;
    if (i >= 0 && i < items.length) cur = items[i].id;
    else if (delta === 1 && pageNo < pages) {
      openAfterLoad = 'first';
      void go({ page: String(pageNo + 1) });
    } else if (delta === -1 && pageNo > 1) {
      openAfterLoad = 'last';
      void go({ page: pageNo > 2 ? String(pageNo - 1) : null });
    }
  }

  // Verdicts.
  let busy = $state(false);
  let reasonPicker = $state<ReturnType<typeof ReasonPicker>>();
  let changer = $state<ReturnType<typeof ChangeLinkDialog>>();
  let asking = $state<{ link: Link; verdict: 'reject' | 'pull' } | null>(null);

  /** The link after a verdict: it stays (updated) or leaves the section, and the next one is up. */
  function apply(out: Link) {
    const q = L.data;
    if (!q) return;
    if (belongs(out, section)) {
      L.set({ ...q, items: q.items.map((l) => (l.id === out.id ? out : l)) });
      void D.reload();
    } else {
      const i = q.items.findIndex((l) => l.id === out.id);
      const rest = q.items.filter((l) => l.id !== out.id);
      L.set({ ...q, items: rest, total: Math.max(0, q.total - 1) });
      if (rest.length) cur = rest[Math.min(Math.max(0, i), rest.length - 1)].id;
      else if (q.total - 1 > 0) {
        openAfterLoad = 'first';
        void L.reload();
      } else {
        cur = null;
        void tick().then(() => document.querySelector<HTMLElement>('h1')?.focus({ preventScroll: true }));
      }
    }
    void loadSeasonalCounts();
  }

  async function send(l: Link, run: () => Promise<Link>, done: (out: Link) => string) {
    if (busy) return;
    busy = true;
    try {
      const out = await run();
      notify(done(out));
      apply(out);
    } catch (err) {
      if (codeOf(err) === 'signed_out') return void fail(err);
      notify(seasonalMessage(err), true);
      if (codeOf(err) === 'link_not_pending' || codeOf(err) === 'not_found') void L.reload();
      throw err;
    } finally {
      busy = false;
    }
  }

  function verdict(v: Verdict) {
    const l = current;
    if (!l || busy) return;
    const name = clean(l.version?.name ?? 'The version');
    const orig = clean(l.original?.name ?? 'the original');
    if (v === 'approve')
      void send(l, async () => (await gql(APPROVE_SEASONAL_LINK, { id: l.id })).approveSeasonalLink, (out) =>
        out.state === 'APPROVED' ? `Link approved. ${name} is the ${clean(out.season.name)} version of ${orig}.` : 'Approved once. Its similarity is low, so a second moderator has to confirm.',
      ).catch(() => {});
    else if (v === 'keep') void send(l, async () => (await gql(KEEP_SEASONAL_LINK, { id: l.id })).keepSeasonalLink, () => `Kept. ${name} shows on the emote page again.`).catch(() => {});
    else {
      asking = { link: l, verdict: v };
      reasonPicker?.open();
    }
  }
  async function rejectWith(reason: string) {
    const a = asking;
    if (!a) return;
    const name = clean(a.link.version?.name ?? 'The version');
    await send(a.link, async () => (await gql(REJECT_SEASONAL_LINK, { id: a.link.id, reason: reason || null })).rejectSeasonalLink, () =>
      a.verdict === 'pull' ? `Link pulled. ${name} stays a normal emote.` : `Link rejected. ${name} stays a normal emote.`,
    );
    asking = null;
  }
  function changed(out: Link) {
    notify(`Changed. ${clean(out.version?.name ?? 'The link')} is back in review as the ${clean(out.season.name)} version of ${clean(out.original?.name ?? 'its original')}.`);
    apply(out);
  }
  function family(f: EmoteFamilyFieldsFragment) {
    if (D.data) D.set({ ...D.data, family: f });
    // The score is worked out against the family: ask for the link again.
    void D.reload();
  }

  function onkeydown(ev: KeyboardEvent) {
    if (ev.defaultPrevented || !allowed || !current) return;
    if (document.querySelector('dialog[open]') || popoverOpen()) return;
    const t = ev.target instanceof Element ? ev.target : null;
    if (t?.closest(TYPING) || ev.repeat) return;
    const k = seasonalKey(ev.key, { ctrl: ev.ctrlKey, meta: ev.metaKey, alt: ev.altKey, shift: ev.shiftKey }, isReported(current));
    if (!k) return;
    if ('move' in k) {
      ev.preventDefault();
      move(k.move);
      return;
    }
    if (section === 'decided' && !isReported(current)) return;
    // The key does what its button does, and only when the button is there and on.
    if (busy || !verdictOpen(current, k.verdict, me)) return;
    ev.preventDefault();
    verdict(k.verdict);
  }

  const hints = $derived(seasonalHints(section === 'reported', section === 'decided'));
  const empty: Record<Section, [string, string]> = {
    pending: ['Nothing waiting.', 'New seasonal links appear here, after their version emote.'],
    second: ['No link waits for a second moderator.', 'Links with a low score appear here after their first approval.'],
    reported: ['No reported links.', 'A reported seasonal version is hidden at once and waits here.'],
    decided: ['Nothing decided yet.', 'Approved and rejected links appear here, newest first.'],
  };
</script>

<svelte:head><title>Seasonal links - Review - Admin - cyex.tv</title></svelte:head>
<svelte:window {onkeydown} />

{#if !allowed}
  <State level={1} role="status" title="Access denied">
    This page requires <code>seasonal.review</code>.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin">Back to admin</a>{/snippet}
  </State>
{:else}
  <Bar title="Seasonal links" count={counts ? `${count(waiting(counts) ?? 0)} waiting` : null} back={can('emotes.review') || can('emotes.review_personal') ? { href: '/admin/review', label: 'Review queue' } : undefined}>
    {#snippet tools()}
      <div class="tabs"><Segmented label="Section" size="s" options={TABS} value={section} onchange={(v) => go({ section: v === 'pending' ? null : v })} /></div>
    {/snippet}
    {#snippet actions()}
      <IconButton label="Refresh" icon="refresh" variant="outline" tip="bottom-end" disabled={L.loading} onclick={() => (L.reload(), loadSeasonalCounts())} />
    {/snippet}
  </Bar>
  {#if items.length}<KeyHints {hints} />{/if}
  <p class="sr-only">J or the right arrow moves to the next link, K or the left arrow to the previous one. A approves the link, or keeps a reported one. R rejects it, or pulls a reported one, after an optional reason. Question mark lists every key.</p>

  <LoadGate source={L} label="Loading seasonal links…">
    {#snippet children()}
      {#if !items.length}
        <State title={empty[section][0]}>{empty[section][1]}</State>
      {:else}
        <div class="work">
          <div class="list">
            <LinkQueue {items} {cur} onpick={(id) => (cur = id)} />
            {#if pages > 1}
              <nav class="adm-pager" aria-label="Queue pages">
                <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1 || L.loading} onclick={() => go({ page: pageNo > 2 ? String(pageNo - 1) : null })}>Previous</button>
                <span class="ui-hint ui-num">{count((pageNo - 1) * PER_PAGE + 1)}-{count(Math.min(total, pageNo * PER_PAGE))} of {count(total)}</span>
                <button class="ui-btn secondary small" type="button" disabled={pageNo >= pages || L.loading} onclick={() => go({ page: String(pageNo + 1) })}>Next</button>
              </nav>
            {:else}
              <p class="adm-pager total">{count(total)} {total === 1 ? 'link' : 'links'}</p>
            {/if}
          </div>
          {#if current}
            <LinkFocus link={current} {detail} ownerSince={ownerSince?.id === ownerId ? ownerSince.at : null} {me} {myName} {place} {total} {hasPrev} {hasNext} {busy}
              onprev={() => move(-1)} onnext={() => move(1)} onverdict={verdict} onchange={() => current && changer?.open(current)} onfamily={family} />
          {/if}
        </div>
      {/if}
    {/snippet}
  </LoadGate>

  <ReasonPicker bind:this={reasonPicker} quick onsubmit={rejectWith} onclose={() => (asking = null)}
    title={asking ? `${asking.verdict === 'pull' ? 'Pull' : 'Reject'} the link of ${clean(asking.link.version?.name ?? 'this version')}` : 'Reason'}
    action={asking?.verdict === 'pull' ? 'Pull' : 'Reject'} hint="Optional. Shown to whoever made the link. The emote itself stays as it is." />
  <ChangeLinkDialog bind:this={changer} {seasons} onsaved={changed} />
{/if}

<style>
  .tabs { min-width: 0; max-width: 100%; overflow-x: auto; scrollbar-width: none; }
  .tabs::-webkit-scrollbar { display: none; }
  .work { display: grid; grid-template-columns: minmax(0, 1fr); gap: 20px; align-items: start; min-width: 0; }
  .list { min-width: 0; border-top: 1px solid var(--border); }
  .total { margin-top: 12px; }
  @media (max-width: 1099.98px) {
    .list :global(.queue) { max-height: 264px; overflow-y: auto; overscroll-behavior: contain; border-bottom: 1px solid var(--border); }
  }
  @media (min-width: 1100px) {
    .work { grid-template-columns: 300px minmax(0, 1fr); }
    .list { position: sticky; top: calc(var(--top-h) + 12px); }
  }
</style>
