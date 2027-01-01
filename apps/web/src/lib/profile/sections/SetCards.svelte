<script lang="ts">
  import { platformLabel } from '$lib/shell/account';
  // An account's sets as cards (7TV's emote sets view): two rows of five emotes (CardThumbs), the name, how full it
  // is, and a mark on the set a channel shows. The owner and editors see all their sets and get
  // "New set" (with SETS); staff with sets.personal get it too, for a further personal set (ADR 0120); everyone else sees the listed ones. Every card opens the set page (/sets/<id>). Built for hundreds of sets: the first SETS_STEP cards, then
  // "Show more" with how many show of how many, and a name filter once there are more than a few.
  // Each card has the set menu (SetActions): right-click, Shift+F10 or the ⋯ button at the end of its name's row. Earned event sets (ADR 0044) follow the personal set with a
  // yellow outline and the sparkles icon and open the event page; they are fixed and always active
  // in chat, so they have no menu, switch or order, and visitors see them too.
  import CardThumbs from './CardThumbs.svelte';
  import SetActions from '$lib/sets/SetActions.svelte';
  import { isMenuKey } from '$lib/sets/set-menu';
  import { forgetProfile } from '../data.svelte';
  import Capacity from '$lib/components/Capacity.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count } from '$lib/format';
  import { fillPercent } from '$lib/sets/public';
  import { setMark } from '$lib/sets/visibility';
  import type { SetVisibility } from '$lib/gql/graphql';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { can } from '$lib/tool/session.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { eventSetsOf, libraryOf, publicSetsOf } from '../data.svelte';
  import NewSetDialog from '../NewSetDialog.svelte';
  import { byName, moreText, SETS_FILTER_FROM, SETS_STEP, shown, showing } from '../scale';
  import type { Picture } from '$lib/emote';

  let { accountId, mine, canCreate, name = '' }: { accountId: string; mine: boolean; canCreate: boolean; name?: string } = $props();

  type Card = { id: string; name: string; kind: string; used: number; capacity: number; /** Null: the card asks for them itself. */ thumbs: Picture[] | null; chat: string | null; visibility?: SetVisibility; isDefault?: boolean; isExtra?: boolean; event?: { slug: string; title: string } };
  /** `eventsUnread`: the earned event sets couldn't be read, so the cards leave them out. */
  type Shown = { cards: Card[]; eventsUnread: boolean };

  const managed = $derived(mine || canCreate);
  // Only staff make further personal sets: nobody else learns of the choice.
  const canPersonal = $derived(can('sets.edit_any') || can('sets.personal'));
  const canMake = $derived(canCreate || canPersonal);
  // The earned event sets as cards, newest earned first; they go right after the personal set (else first).
  const withEvents = (cards: Card[], earned: Awaited<ReturnType<typeof eventSetsOf>>): Card[] => {
    const events: Card[] = earned.map((h) => ({ id: h.set.id, name: h.set.name, kind: 'EVENT', used: h.set.slotsUsed, capacity: h.set.capacity, thumbs: h.set.emotes.map((m) => m.emote), chat: null,
      event: { slug: h.event.slug, title: h.event.title } }));
    const at = cards.findIndex((c) => c.kind === 'PERSONAL') + 1;
    return [...cards.slice(0, at), ...events, ...cards.slice(at)];
  };
  const L = loader<Shown>(async () => {
    const asked = eventSetsOf(accountId).catch(() => null);
    if (!(mine || canCreate)) {
      const [sets, earned] = await Promise.all([publicSetsOf(accountId), asked]);
      return { eventsUnread: !earned, cards: withEvents(sets.map((s) => ({ id: s.id, name: s.name, kind: s.kind, used: s.slotsUsed, capacity: s.capacity, thumbs: s.preview.map((m) => m.emote), chat: s.active ? 'chat' : null })), earned ?? []) };
    }
    const [lib, earned] = await Promise.all([libraryOf(accountId, mine), asked]);
    const active = new Map(lib.channels.filter((c) => c.activeSetId).map((c) => [c.activeSetId!, c.platform]));
    return {
      eventsUnread: !earned,
      cards: withEvents(lib.sets.map((s) => ({ id: s.id, name: s.name, kind: s.kind, isDefault: s.isDefault, isExtra: s.isExtra, used: s.slotsUsed, capacity: s.capacity, thumbs: null, visibility: s.visibility,
        chat: active.has(s.id) ? platformLabel(active.get(s.id)!) : null })), earned ?? []),
    };
  });
  let dlg = $state<NewSetDialog>();
  let steps = $state(1);
  let find = $state('');
  const kindLabel = (k: string) => (k === 'PERSONAL' ? 'Personal' : k === 'GLOBAL' ? 'Global' : k === 'EVENT' ? 'Event' : 'Channel');

  // ---- The set menu.
  let acts = $state<SetActions>();
  const menuSet = (s: Card) => ({ id: s.id, name: s.name, kind: s.kind, ownerId: accountId, capacity: s.capacity, isDefault: s.isDefault, isExtra: s.isExtra });
  function openMenu(e: MouseEvent, s: Card) {
    e.preventDefault();
    acts?.open(menuSet(s), e);
  }
  async function refresh() {
    forgetProfile('library:');
    await L.reload();
  }
</script>

<LoadGate source={L} label="Loading sets…">
  {#snippet children(lib)}
    <PageHead title="Emote sets" line={managed
      ? `${count(lib.cards.length)} ${lib.cards.length === 1 ? 'set' : 'sets'}. Each channel shows one active set; a personal set follows ${mine ? 'you' : 'them'} to every channel that allows it.`
      : `${count(lib.cards.length)} public ${lib.cards.length === 1 ? 'set' : 'sets'}.`}>
      {#snippet actions()}
        {#if canMake}<button class="btn btn-s btn-primary" type="button" onclick={() => dlg?.open()}><Icon name="plus" size={15} />New set</button>{/if}
      {/snippet}
    </PageHead>
    {#if lib.eventsUnread}<RetryNote onretry={() => void L.reload()}>Couldn’t load the event sets.</RetryNote>{/if}
    {#if !lib.cards.length && !lib.eventsUnread}
      <State title="No sets yet">
        {#if managed}Create a set for {mine ? 'your' : 'the'} channel, then set it active in Channels.{:else}<bdi>{name || 'This account'}</bdi> doesn’t have any public sets yet.{/if}
        {#snippet actions()}
          {#if canMake}<button class="btn btn-s btn-primary" type="button" onclick={() => dlg?.open()}><Icon name="plus" size={15} />New set</button>{/if}
        {/snippet}
      </State>
    {:else if lib.cards.length}
      {@const matching = byName(lib.cards, find)}
      {@const visible = matching.slice(0, shown(matching.length, steps, SETS_STEP))}
      {#if lib.cards.length > SETS_FILTER_FROM}
        <div class="filter">
          <label class="find">
            <span class="sr-only">Filter sets by name</span>
            <Icon name="search" size={15} />
            <input class="input" type="search" placeholder="Filter sets…" autocomplete="off" bind:value={find} oninput={() => (steps = 1)} />
          </label>
          {#if find.trim()}<span class="ui-hint ui-num" aria-live="polite">{count(matching.length)} of {count(lib.cards.length)}</span>{/if}
        </div>
      {/if}
      {#if !matching.length}
        <State bare title="No sets match “{find.trim()}”." />
      {/if}
      <ul class="cards contact-sheet">
        {#each visible as s (s.id)}
          {@const p = fillPercent(s.used, s.capacity)}
          {@const mark = setMark(s.visibility)}
          <!-- The card's link and ⋯ button take focus; this only catches their right-click and Shift+F10. -->
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <li oncontextmenu={(e) => { if (!s.event) openMenu(e, s); }} onkeydown={(e) => {
            if (!s.event && isMenuKey(e)) { e.preventDefault(); acts?.open(menuSet(s), e.target as HTMLElement); }
          }}>
            <a class="card" class:menu={!s.event} class:personal={s.kind === 'PERSONAL'} class:event={!!s.event} class:active={!!s.chat} href={s.event ? `/events/${encodeURIComponent(s.event.slug)}` : `/sets/${s.id}`} data-set-card={s.id}>
              <CardThumbs id={s.id} emotes={s.thumbs} used={s.used} capacity={s.capacity} />
              <span class="row">
                <strong class="nm"><bdi>{clean(s.name)}</bdi></strong>
                {#if mark}<span class="vis" title={mark.label}><Icon name={mark.icon} size={14} /><span class="sr-only">{mark.label}</span></span>{/if}
                {#if s.kind === 'PERSONAL'}<span class="star" title="Personal set: shown wherever you chat"><Icon name="star" size={15} /><span class="sr-only">Personal set</span></span>{/if}
                {#if s.event}<span class="spark" title="Event set: earned in {clean(s.event.title)}"><Icon name="sparkles" size={15} /><span class="sr-only">Event set: earned in {clean(s.event.title)}</span></span>{/if}
                {#if s.chat}<span class="on" title={s.chat === 'chat' ? 'Shown in chat' : `Active in ${s.chat} chat`}><Icon name="emote" size={15} /><span class="sr-only">{s.chat === 'chat' ? 'Shown in chat' : `Active in ${s.chat} chat`}</span></span>{/if}
              </span>
              <span class="meta">{kindLabel(s.kind)}</span>
              <span class="cap">
                <span class="bar" role="meter" aria-label="How full" aria-valuemin={0} aria-valuemax={100} aria-valuenow={p}>
                  <span class="fill" class:full={p >= 90} style:width="{p}%"></span>
                </span>
                <span class="n"><Capacity used={s.used} capacity={s.capacity} /></span>
              </span>
            </a>
            {#if !s.event}
              <button class="ui-icon menu-btn" type="button" aria-label="Set actions for {clean(s.name)}" aria-haspopup="menu" aria-expanded={acts?.openFor(s.id) ?? false}
                onclick={(e) => acts?.open(menuSet(s), e.currentTarget)}><Icon name="more" size={16} /></button>
            {/if}
          </li>
        {/each}
      </ul>
      {#if visible.length < matching.length}
        <div class="more">
          <span class="ui-hint ui-num">{showing(visible.length, matching.length)}</span>
          <button class="btn btn-s" type="button" onclick={() => steps++}>{moreText(visible.length, matching.length, SETS_STEP)}</button>
        </div>
      {/if}
    {/if}
    <NewSetDialog bind:this={dlg} ownerId={accountId} {mine} channel={canCreate} personal={canPersonal} />
    <SetActions bind:this={acts} onchanged={() => void refresh()} />
  {/snippet}
</LoadGate>

<style>
  .filter { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; min-height: 52px; margin-bottom: 16px; border-bottom: 1px solid var(--border); }
  .find { position: relative; display: block; width: min(280px, 100%); }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .input { width: 100%; height: var(--ctl-s, 32px); padding-left: 32px; font-size: var(--t-small); }
  .more { display: grid; justify-items: center; gap: 10px; padding: 24px 0 8px; }
  /* A contact sheet (redesign round 2): the sets share hairlines, no cards (app.css .contact-sheet). */
  .cards { list-style: none; margin: 0; padding: 0; grid-template-columns: repeat(auto-fill, minmax(min(250px, 100%), 1fr)); }
  .cards > li { position: relative; }
  /* The menu button sits at the end of the name's row, after the set's marks, where it covers
     nothing: quiet until the pointer or focus is on it. The rows under the name have fixed heights,
     so its place is counted from the card's bottom edge. */
  .menu-btn { position: absolute; right: 6px; bottom: 60px; width: var(--ctl-s); height: var(--ctl-s); min-width: 0; border-color: transparent; background: none; color: var(--dim);
    transition: color var(--fast), background-color var(--fast); }
  .menu-btn:focus-visible { color: var(--text); }
  @media (hover: hover) and (pointer: fine) { .menu-btn:hover { color: var(--text); background: var(--surface-2); } }
  .card.menu .row { padding-right: 28px; }
  /* A finger gets the larger button, centred on the same row. */
  :global(html[data-input='touch']) .menu-btn { right: 2px; bottom: 54px; width: 44px; height: 44px; }
  :global(html[data-input='touch']) .card.menu .row { padding-right: 36px; }
  .card { display: grid; gap: 8px; height: 100%; padding: 14px; color: var(--text); text-decoration: none;
    transition: background-color var(--fast); }
  .card:active { opacity: .7; transition: none; }
  /* The set a channel shows in the accent and the personal set in pink: a 1px outline inside the card and the name in
     that colour, each with its own icon (lightning, star). */
  .card.active { box-shadow: inset 0 0 0 1px var(--accent); }
  .card.active .nm, .card.active .on { color: var(--accent-text); }
  .card.personal { box-shadow: inset 0 0 0 1px var(--pink); }
  .card.personal .nm, .card.personal .star { color: var(--pink); }
  .star { display: inline-grid; }
  /* An earned event set: the same outline in yellow, with the sparkles. */
  .card.event { box-shadow: inset 0 0 0 1px var(--yellow); }
  .card.event .nm, .card.event .spark { color: var(--yellow); }
  .spark { display: inline-grid; }
  @media (forced-colors: active) { .card.personal, .card.event, .card.active { outline: 1px solid Highlight; outline-offset: -1px; } }
  .card:focus-visible { outline-offset: -2px; }
  .row { display: flex; align-items: center; gap: 8px; min-width: 0; height: 24px; margin-top: 2px; }
  .nm { flex: 1; min-width: 0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .vis { display: inline-grid; color: var(--dim); }
  .on { display: inline-grid; color: var(--accent-text); }
  .meta { height: 18px; font-size: var(--t-fine); line-height: 18px; color: var(--dim); }
  .cap { display: flex; align-items: center; gap: 10px; height: 16px; font-family: var(--font-mono); font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .bar { flex: 1; min-width: 0; height: 3px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .fill { display: block; height: 100%; background: var(--primary); }
  .fill.full { background: var(--yellow); }
  .n { flex: none; }
  @media (forced-colors: active) { .fill { background: Highlight; } }
</style>
