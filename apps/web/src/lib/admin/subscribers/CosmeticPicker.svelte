<script lang="ts">
  // Picks the badges and paints for a step: a second dialog over the step's own, with Badges and
  // Paints tabs, a search and a grid of real previews. Picking is a toggle with a check mark; what
  // another step already gives is dimmed with "In the 6 months reward" and can't be picked. Arrow
  // keys move over the grid, Escape closes this dialog first (then the step's), and focus goes back
  // to the button that opened it. The picks are written to `items` as they are made; Done closes.
  import { tick } from 'svelte';
  import { badgeMatches, badgeName } from '$lib/cosmetics/site-name.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Badge, Catalog, Paint } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import { gridKeys } from '$lib/admin/ui/pick';
  import { itemKey, MAX_ITEMS, rewardPhrase, type Item, type Kind } from '../subscriber-rewards';

  type Taken = Map<string, { minMonths: number }>;
  type Props = {
    catalog: Catalog | null;
    /** The catalog could not be loaded. */
    failed?: boolean;
    taken: Taken;
    items: Item[];
    /** What a cosmetic taken by another bundle says, by that bundle's `minMonths`: "the 6 months reward". */
    phrase?: (minMonths: number) => string;
  };
  let { catalog, failed = false, taken, items = $bindable(), phrase = rewardPhrase }: Props = $props();

  let dialog: Dialog;
  let tab = $state<'BADGE' | 'PAINT'>('BADGE');
  let find = $state('');
  const q = $derived(find.trim().toLowerCase());

  export function open() {
    find = '';
    dialog.open();
    // The cursor goes to the search: type a name, or arrow down into the grid.
    void tick().then(() => searchBox?.focus());
  }
  let searchBox = $state<HTMLInputElement>();
  function intoGrid(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown') return;
    const first = dialogEl()?.querySelector<HTMLElement>('.tile');
    if (first) {
      e.preventDefault();
      first.focus();
    }
  }
  const dialogEl = () => searchBox?.closest('dialog') ?? null;

  const badges = $derived<Badge[]>(catalog ? [...catalog.badges.values()] : []);
  const paints = $derived<Paint[]>(catalog ? [...catalog.paints.values()] : []);
  const list = $derived((tab === 'BADGE' ? badges : paints).filter((c) => !q || (tab === 'BADGE' ? badgeMatches(c, q) : c.name.toLowerCase().includes(q))));
  const total = $derived(tab === 'BADGE' ? badges.length : paints.length);
  const on = (kind: Kind, id: string) => items.some((i) => i.kind === kind && i.id === id);
  const full = $derived(items.length >= MAX_ITEMS);
  const takenBy = (kind: Kind, id: string) => taken.get(itemKey({ kind, id })) ?? null;

  function toggle(kind: Kind, id: string) {
    if (takenBy(kind, id)) return;
    if (on(kind, id)) items = items.filter((i) => !(i.kind === kind && i.id === id));
    else if (!full) items = [...items, { kind, id }];
  }
  const sample = 'Your name';
</script>

<Dialog bind:this={dialog} title="Pick cosmetics" wide class="cosmetic-picker">
  <div class="bar ui-compact">
    <Segmented label="Kind" size="s" options={[{ value: 'BADGE', label: `Badges ${count(badges.length)}` }, { value: 'PAINT', label: `Paints ${count(paints.length)}` }]} value={tab} onchange={(v) => (tab = v)} />
    <label class="find">
      <Icon name="search" size={15} />
      <span class="sr-only">Search {tab === 'BADGE' ? 'badges' : 'paints'}</span>
      <input class="ui-input" type="search" bind:this={searchBox} bind:value={find} onkeydown={intoGrid} placeholder="Search…" autocomplete="off" spellcheck="false" maxlength="64" />
    </label>
  </div>
  <div class="grid-wrap">
    {#if failed}
      <p class="none" role="alert">Couldn’t load the badges and paints. Close this and try again.</p>
    {:else if !catalog}
      <ul class="adm-sheet sk" aria-hidden="true">{#each Array(6) as _, i (i)}<li class="adm-cell"><span class="s1"></span><span class="s2"></span></li>{/each}</ul>
    {:else if !total}
      <p class="none">No {tab === 'BADGE' ? 'badges' : 'paints'} yet. <a href={tab === 'BADGE' ? '/admin/cosmetics/badges' : '/admin/cosmetics/paints'}>Create {tab === 'BADGE' ? 'one under Badges' : 'one under Paints'} first.</a></p>
    {:else if !list.length}
      <p class="none">Nothing matches that name.</p>
    {:else}
      <ul class="adm-sheet" style="--cell: {tab === 'BADGE' ? 132 : 176}px" use:gridKeys aria-label={tab === 'BADGE' ? 'Badges' : 'Paints'}>
        {#each list as c, i (c.id)}
          {@const by = takenBy(tab, c.id)}
          {@const picked = on(tab, c.id)}
          <li>
            <button class="adm-cell tile" class:on={picked} class:taken={!!by} type="button" data-item={c.id} aria-pressed={picked} aria-disabled={by || (!picked && full) ? 'true' : undefined}
              title={by ? `In ${phrase(by.minMonths)}` : undefined} tabindex={i === 0 ? 0 : -1} onclick={() => toggle(tab, c.id)}>
              <span class="tick"><Icon name="check" size={14} /></span>
              <span class="pic">
                {#if tab === 'BADGE'}<BadgeIcon badge={c as Badge} size={36} />{:else}<PaintedName name={sample} paint={c as Paint} />{/if}
              </span>
              <span class="nm"><bdi>{clean(tab === 'BADGE' ? badgeName(c) : c.name)}</bdi></span>
              <span class="sub">{#if by}In {phrase(by.minMonths)}{:else if picked}Picked{:else if full}Up to {MAX_ITEMS}{:else}&nbsp;{/if}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  {#snippet footer()}
    <span class="count ui-num" aria-live="polite">{count(items.length)} selected</span>
    <button class="ui-btn primary" type="button" onclick={() => dialog.close()}>Done</button>
  {/snippet}
</Dialog>

<style>
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin-bottom: 8px; }
  .find { position: relative; flex: 1 1 160px; min-width: 0; display: block; }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--dim); pointer-events: none; }
  .find .ui-input { width: 100%; padding-left: 32px; min-height: var(--ctl-h); }
  .grid-wrap { min-height: 220px; max-height: min(52vh, 420px); overflow: auto; overscroll-behavior: contain; border: 1px solid var(--border); border-bottom: 0; border-right: 0; }
  .grid-wrap .adm-sheet { border: 0; }
  /* Tall enough for the icon, the name and a two-line note ("In the 6 months reward"). */
  .tile { height: 156px; justify-items: center; text-align: center; }
  .tile .sub { justify-content: center; min-height: 36px; white-space: normal; text-align: center; line-height: 1.3; overflow: visible; }
  .tile.taken { cursor: not-allowed; }
  .tile.taken .pic, .tile.taken .nm { opacity: .45; }
  .tile[aria-disabled='true']:not(.on) .pic { opacity: .45; }
  .none { margin: 0; padding: 20px 16px; font-size: var(--t-small); color: var(--muted); border-bottom: 1px solid var(--border); border-right: 1px solid var(--border); }
  .sk .adm-cell { height: 156px; }
  .sk span { display: block; height: 14px; margin: 8px auto 0; background: var(--elevated-2); border-radius: var(--radius-sm); }
  .sk .s1 { width: 36px; height: 36px; margin-top: 10px; }
  .sk .s2 { width: 60%; }
  .count { margin-right: auto; font-size: var(--t-small); color: var(--muted); }
</style>
