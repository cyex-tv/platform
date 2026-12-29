<script lang="ts">
  // An event (ADR 0044): a staff campaign that gives one event set, and maybe badges and paints.
  // Public: the banner, the title and description, how to earn it (the claim window and its role),
  // the set's emotes in the browse grid, the badges and paints it gives, and how many people hold
  // it (a count, never names). Claim shows for a signed-in viewer who doesn't hold it while the
  // window is open; a holder sees "You have this", a signed-out viewer a sign-in link. The server
  // answers without the session, so once the viewer is known the page asks again from the browser
  // for `held` (and for a draft, which only staff may open).
  import { page } from '$app/state';
  import { badgeName, cosmeticName } from '$lib/cosmetics/site-name.svelte';
  import { ApiError, gql } from '$lib/api';
  import BrowseGrid from '$lib/components/browse/BrowseGrid.svelte';
  import { EMPTY } from '$lib/components/browse/selection';
  import { goalLabel, progressText } from '$lib/admin/gift-goals';
  import FactRows from '$lib/components/FactRows.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import State from '$lib/components/State.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import { safeUrl } from '$lib/cosmetics/paint';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { reduced } from '$lib/cosmetics/reduced.svelte';
  import { avifTwin } from '$lib/cosmetics/paintFile';
  import { avifSupported } from '$lib/avif-support';
  import { forgetProfile } from '$lib/profile/data.svelte';
  import { clean, count, date } from '$lib/format';
  import { CLAIM_EVENT, EVENT_PAGE, MY_EVENT_GIFT_PROGRESS } from '$lib/queries';
  import type { EventPageQuery } from '$lib/gql/graphql';
  import InspectorLayout from '$lib/shell/InspectorLayout.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import { stillMe } from '$lib/tool/same-account';
  import { session } from '$lib/tool/session.svelte';

  type Event = NonNullable<EventPageQuery['event']>;
  let { data } = $props();

  // What the browser read once the viewer was known (`held` is only answered to a signed-in caller).
  let late = $state<{ slug: string; event: Event | null } | null>(null);
  $effect(() => {
    if (!session.me) return;
    const slug = data.slug;
    let gone = false;
    gql(EVENT_PAGE, { slug })
      .then((r) => {
        if (!gone) late = { slug, event: r.event ?? null };
      })
      .catch(() => {
        if (!gone) late = { slug, event: null };
      });
    return () => (gone = true);
  });
  const asked = $derived(late?.slug === data.slug ? late : null);
  // Signed in with nothing found yet: wait for the browser's own read before saying "not found".
  const checking = $derived(!data.event && !!session.me && !asked);
  // What a claim changed, until the page is read again.
  let claimed = $state<{ id: string; held: boolean; holderCount: number; claimOpen: boolean } | null>(null);
  const base = $derived<Event | null>(asked?.event ?? data.event ?? null);
  const ev = $derived(base && claimed?.id === base.id ? { ...base, ...claimed } : base);
  const title = $derived(ev ? clean(ev.title) : '');
  // Signed in but the browser's read hasn't come back: `held` isn't known yet, so Claim waits.
  const knownHeld = $derived(!session.me || !!asked || claimed?.id === ev?.id);

  // Your own progress toward the gift goals, once the viewer is known (never anyone else's).
  type Mine = { eventId: string; gifts: number; goals: { goalId: string; giftsNeeded: number; gifts: number; reached: boolean }[] };
  let mine = $state<Mine | null>(null);
  $effect(() => {
    const id = ev?.id;
    if (!session.me || !id || !ev?.giftGoals.length) {
      mine = null;
      return;
    }
    let gone = false;
    gql(MY_EVENT_GIFT_PROGRESS, { eventId: id })
      .then((r) => {
        if (!gone) mine = { eventId: id, ...r.myEventGiftProgress };
      })
      .catch(() => {
        // Progress is a nicety: without it the goals still show.
        if (!gone) mine = null;
      });
    return () => (gone = true);
  });
  const progressOf = (needed: number) => (mine && mine.eventId === ev?.id ? (mine.goals.find((g) => g.giftsNeeded === needed) ?? null) : null);

  // The widest picture file of the banner (its still frame under reduced motion).
  const avif = avifSupported();
  const banner = $derived.by(() => {
    const img = ev?.banner;
    if (!img) return null;
    // Sizes are chosen among the WebP files; the chosen one may then take its AVIF twin.
    const webp = img.files.filter((f) => f.name.endsWith('.webp'));
    const stills = reduced.on && img.animated ? webp.filter((f) => f.isStatic) : webp.filter((f) => !f.isStatic);
    const pool = stills.length ? stills : webp;
    const f = pool.reduce<(typeof pool)[number] | null>((a, b) => (!a || b.width > a.width ? b : a), null);
    const url = f ? safeUrl(`${img.host.replace(/\/+$/, '')}/${avifTwin(img.files, f.name, avif)}`) : null;
    return url && f ? { url, width: f.width, height: f.height } : null;
  });

  const members = $derived(ev?.set.emotes ?? []);
  const cards = $derived(members.map((m) => ({ ...m.emote, shownName: m.name !== m.emote.name ? m.name : undefined })));

  const span = $derived.by(() => {
    if (!ev) return '';
    const { claimFrom: from, claimUntil: until } = ev;
    if (from && until) return `Claim from ${date(from)} to ${date(until)}.`;
    if (from) return `Claim from ${date(from)}, with no end date.`;
    if (until) return `Claim until ${date(until)}.`;
    return '';
  });
  const hasClaim = $derived(!!ev && !!(ev.claimFrom || ev.claimUntil));
  const stateLabel = $derived(ev?.state === 'LIVE' ? 'Live' : ev?.state === 'ENDED' ? 'Ended' : 'Draft');

  let busy = $state(false);
  let failure = $state('');
  const MESSAGES: Record<string, string> = {
    claim_closed: 'The claim for this event is closed.',
    claim_role_required: 'Only accounts with the required role can claim this event set.',
    already_held: 'You already have this event set.',
  };
  async function claim() {
    if (!ev || busy) return;
    const { id, holderCount, claimOpen } = ev;
    busy = true;
    failure = '';
    try {
      // Another account signed in meanwhile: the page is loading again.
      if (!(await stillMe())) return;
      const r = (await gql(CLAIM_EVENT, { eventId: id })).claimEvent;
      claimed = { id: r.id, held: !!r.held, holderCount: r.holderCount, claimOpen: r.claimOpen };
      forgetProfile('library:events:');
    } catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      failure = MESSAGES[code] ?? (e instanceof ApiError ? e.message : 'Couldn’t claim it. Try again.');
      if (code === 'already_held') claimed = { id, held: true, holderCount, claimOpen };
    } finally {
      busy = false;
    }
  }
  const signin = $derived(`/signin?back=${encodeURIComponent(page.url.pathname)}`);
</script>

<svelte:head>
  {#if ev}
    <title>{title} - cyex.tv</title>
  {:else}
    <title>{checking ? 'Loading event' : 'Event not found'} - cyex.tv</title>
  {/if}
</svelte:head>

{#snippet side(e: Event)}
  <PanelBlock title="Claim">
    <div class="claim">
      {#if e.held}
        <p class="have" data-testid="event-held"><Icon name="check" size={16} />You have this</p>
        <p class="pb-hint">Its emotes show wherever you chat.</p>
      {:else if !session.me}
        {#if e.claimOpen}
          {#if session.known}
            <a class="btn btn-s btn-primary" href={signin}><Icon name="sparkles" size={16} />Sign in to claim</a>
          {:else}
            <button class="btn btn-s btn-primary" type="button" disabled><Icon name="sparkles" size={16} />Claim</button>
          {/if}
        {:else}
          <p class="pb-hint">{hasClaim ? 'The claim is closed.' : 'This event set can’t be claimed.'}</p>
        {/if}
      {:else if e.claimOpen}
        <button class="btn btn-s btn-primary" type="button" disabled={busy || !knownHeld} onclick={claim}><Icon name="sparkles" size={16} />Claim</button>
      {:else}
        <p class="pb-hint">{hasClaim ? 'The claim is closed.' : 'This event set can’t be claimed.'}</p>
      {/if}
      {#if failure}<p class="fail" role="alert">{failure}</p>{/if}
    </div>
  </PanelBlock>
  <PanelBlock title="Details">
    <FactRows label="Details" items={[
      { label: 'Status', value: stateLabel },
      { label: 'Held by', value: `${count(e.holderCount)} ${e.holderCount === 1 ? 'person' : 'people'}` },
      { label: 'Emotes', value: `${count(members.length)} of ${count(e.set.capacity)}` },
    ]} />
  </PanelBlock>
  <PanelBlock title="How to earn">
    <ul class="how">
      {#if hasClaim}
        <li>{span}{e.claimRoleName ? ` Open to accounts with the ${clean(e.claimRoleName)} role.` : ' Open to anyone signed in.'}</li>
      {:else}
        <li>Not open to claim.</li>
      {/if}
      <li>Staff can give it to you, and a redeem code can include it.</li>
    </ul>
  </PanelBlock>
  {#if e.badges.length || e.paints.length}
    <PanelBlock title="Also gives">
      <ul class="gives">
        {#each e.badges as b (b.id)}
          <li><BadgeIcon badge={b} size={28} label /><span><span class="sr-only">Badge: </span>{clean(badgeName(b))}</span></li>
        {/each}
        {#each e.paints as p (p.id)}
          <li class="paint"><span class="sr-only">Paint: </span><PaintedName name={clean(p.name)} paint={p} /></li>
        {/each}
      </ul>
    </PanelBlock>
  {/if}
{/snippet}

{#if ev}
  {#key ev.id}
    <InspectorLayout title="Event" label="About {title}" testid="event-panel">
      {#snippet panel()}{@render side(ev)}{/snippet}
      {#snippet head()}
        <header class="head" aria-labelledby="event-h">
          {#if banner}
            <img class="banner" src={banner.url} width={banner.width} height={banner.height} alt="" />
          {/if}
          <h1 class="page-title" id="event-h"><bdi>{title}</bdi></h1>
          <p class="meta">
            <span class="state" class:live={ev.state === 'LIVE'}>{stateLabel}</span>
            <span><span class="ui-num">{count(ev.holderCount)}</span> {ev.holderCount === 1 ? 'person has' : 'people have'} this set</span>
          </p>
          {#if ev.description.trim()}<p class="about">{clean(ev.description)}</p>{/if}
        </header>
      {/snippet}
      <h2 class="sec">Emotes in {clean(ev.set.name)}</h2>
      {#if members.length}
        <BrowseGrid items={cards} eager={12} label="Emotes in {title}" selecting={false} sel={EMPTY} onstep={() => {}} onstart={() => {}} />
      {:else}
        <State title="No emotes yet.">Staff haven’t added any emotes to this set.</State>
      {/if}
      {#if ev.giftGoals.length}
        <section class="goals" aria-labelledby="goals-h" data-testid="gift-goals">
          <h2 class="sec" id="goals-h">Gift goals</h2>
          <p class="goals-about">
            Gift subscriptions during the event to unlock rewards. A one-year gift counts as 12.
            <a href="/me/subscription">Gift a subscription</a>
          </p>
          <ol class="goal-list">
            {#each ev.giftGoals as g (g.giftsNeeded)}
              {@const p = progressOf(g.giftsNeeded)}
              <li class="goal" class:done={p?.reached}>
                <div class="gtop">
                  <h3 class="gifts">{goalLabel(g.giftsNeeded)}</h3>
                  <span class="win ui-num">{date(g.countsFrom)} to {date(g.countsUntil)}</span>
                  {#if p}
                    <span class="mine ui-num" class:ok={p.reached}>{#if p.reached}<Icon name="check" size={14} />Unlocked{:else}{progressText(p.gifts, g.giftsNeeded)}{/if}</span>
                  {/if}
                </div>
                {#if p && !p.reached}<span class="bar" role="meter" aria-label={progressText(p.gifts, g.giftsNeeded)} aria-valuemin="0" aria-valuemax={g.giftsNeeded} aria-valuenow={Math.min(p.gifts, g.giftsNeeded)}><i style:width="{Math.round((Math.min(p.gifts, g.giftsNeeded) / g.giftsNeeded) * 100)}%"></i></span>{/if}
                <ul class="gives">
                  {#each g.cosmetics as c (c.kind + c.id)}
                    {#if c.kind === 'BADGE' && c.badge}
                      <li><BadgeIcon badge={c.badge} size={28} label /><span><span class="sr-only">Badge: </span>{clean(cosmeticName(c))}</span></li>
                    {:else if c.paint}
                      <li class="paint"><span class="sr-only">Paint: </span><PaintedName name={clean(cosmeticName(c))} paint={c.paint} /></li>
                    {/if}
                  {/each}
                </ul>
              </li>
            {/each}
          </ol>
          {#if !session.me && session.known}<p class="goals-about"><a href={signin}>Sign in</a> to see your own progress.</p>{/if}
        </section>
      {/if}
    </InspectorLayout>
  {/key}
{:else if checking}
  <ColumnLayout top>
    <div class="missing"><State kind="loading" title="Loading event…" /></div>
  </ColumnLayout>
{:else}
  <ColumnLayout top>
    <div class="missing">
      <State level={1} role="status" title="Event not found.">
        The link may be wrong, or the event isn’t public yet.
        {#snippet actions()}
          <a class="btn btn-s btn-primary" href="/search">Browse emotes</a>
          <a class="btn btn-s" href="/">Home</a>
        {/snippet}
      </State>
    </div>
  </ColumnLayout>
{/if}

<style>
  .head { display: grid; gap: 10px; margin-bottom: 20px; }
  .head h1 { margin: 0; min-width: 0; overflow-wrap: anywhere; }
  .banner { display: block; width: 100%; height: auto; max-height: 240px; object-fit: cover; border-radius: var(--radius); background: var(--surface); }
  .meta { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 20px; margin: 0; font-size: var(--t-small); color: var(--muted); }
  .state { padding: 1px 8px; border: 1px solid var(--border); border-radius: var(--radius-sm); font-size: var(--t-fine); }
  .state.live { color: var(--green); border-color: currentColor; }
  .about { margin: 0; max-width: var(--measure); color: var(--text); white-space: pre-line; overflow-wrap: anywhere; }
  .sec { margin: 0 0 12px; font-size: var(--t-small); font-weight: 600; color: var(--muted); }
  .claim { display: grid; gap: 10px; justify-items: start; }
  .claim .btn { width: 100%; }
  .have { display: inline-flex; align-items: center; gap: 8px; margin: 0; font-weight: 600; color: var(--green); }
  .fail { margin: 0; font-size: var(--t-small); color: var(--red); }
  .how { margin: 0; padding-left: 18px; display: grid; gap: 6px; font-size: var(--t-small); color: var(--muted); }
  .gives { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .gives li { display: flex; align-items: center; gap: 10px; min-width: 0; font-size: var(--t-small); font-weight: 600; }
  .gives .paint { font-size: var(--t-body); }
  .goals { display: grid; gap: 8px; margin-top: 24px; }
  .goals .sec { margin: 0; }
  .goals-about { margin: 0; font-size: var(--t-small); color: var(--muted); }
  .goals-about a { color: var(--accent-text); }
  .goal-list { display: grid; gap: 8px; margin: 0; padding: 0; list-style: none; }
  .goal { display: grid; gap: 8px; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-card, var(--radius)); background: var(--surface); min-width: 0; }
  .goal.done { border-color: color-mix(in srgb, var(--green) 45%, var(--border)); }
  .gtop { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 12px; }
  .gifts { margin: 0; font-size: var(--t-ui); font-weight: 600; }
  .win { font-size: var(--t-fine); color: var(--muted); }
  .mine { margin-left: auto; display: inline-flex; align-items: center; gap: 4px; font-size: var(--t-small); font-weight: 600; color: var(--text); }
  .mine.ok { color: var(--green); }
  .bar { display: block; height: 3px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--primary); }
  .goal .gives { display: flex; flex-wrap: wrap; gap: 8px 20px; }
  .missing { display: grid; gap: 16px; min-height: 50svh; align-content: start; padding-bottom: 40px; }
</style>
