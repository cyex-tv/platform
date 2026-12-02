<script lang="ts">
  // A list of notifications, the same in the bell's panel and on your profile's Notifications tab:
  // NotificationRows grouped by day (Today, Earlier; the labels only show when both have
  // something), or, while the list isn't there yet (`items` null), skeleton rows of the real row
  // height, so what it sits in opens at its size and nothing jumps when the rows arrive.
  //
  // The list is one tab stop: ↑ ↓ Home End move between the rows, → reaches a row's "Mark as
  // read" and ← goes back. Tab leaves the list.
  import { byDay } from './notifications';
  import type { Note } from './inbox.svelte';
  import NotificationRow from './NotificationRow.svelte';

  type Props = {
    items: Note[] | null;
    onpick?: (n: Note) => void;
    onread?: (n: Note) => void | Promise<unknown>;
    navigate?: boolean;
    pickedId?: string | null;
    /** How many skeleton rows stand in while loading. */
    placeholders?: number;
    /** Group by day. */
    days?: boolean;
    /** The height (px) the skeleton holds while loading: what the list will most likely fill. */
    hold?: number;
  };
  let { items, onpick, onread, navigate = true, pickedId = null, placeholders = 8, days = true, hold }: Props = $props();

  const groups = $derived(items ? (days ? byDay(items) : items.length ? [{ label: null, items }] : []) : []);
  let root = $state<HTMLElement>();
  // The row Tab lands on: the last one that had focus, else the first.
  let current = $state<string | null>(null);
  const active = $derived(items?.some((n) => n.id === current) ? current : (items?.[0]?.id ?? null));

  const mains = () => [...(root?.querySelectorAll<HTMLElement>('[data-note-main]') ?? [])];
  function onkeydown(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const row = el.closest?.('[data-note-row]');
    if (!row || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      const to = row.querySelector<HTMLElement>(e.key === 'ArrowRight' ? '[data-note-mark]' : '[data-note-main]');
      if (to && to !== el) {
        e.preventDefault();
        to.focus();
      }
      return;
    }
    const list = mains();
    const at = list.indexOf(row.querySelector<HTMLElement>('[data-note-main]')!);
    let next = -1;
    if (e.key === 'ArrowDown') next = Math.min(at + 1, list.length - 1);
    else if (e.key === 'ArrowUp') next = Math.max(at - 1, 0);
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = list.length - 1;
    if (next < 0) return;
    e.preventDefault();
    list[next]?.focus();
  }
</script>

<div class="nlist" bind:this={root} {onkeydown} role="presentation">
  {#if items === null}
    <ul class="rows" aria-hidden="true" style:min-height={hold ? `${hold}px` : undefined} style:align-content="start">
      {#each { length: placeholders } as _, i (i)}
        <li class="ph"><span class="ui-skeleton ic"></span><span class="ui-skeleton ln" style:width="{[72, 54, 86, 61][i % 4]}%"></span></li>
      {/each}
    </ul>
    <span class="sr-only" role="status">Loading notifications…</span>
  {:else}
    {#each groups as g (g.label ?? 'all')}
      {#if g.label}<h3 class="day">{g.label}</h3>{/if}
      <ul class="rows">
        {#each g.items as n (n.id)}
          <li onfocusin={() => (current = n.id)}>
            <NotificationRow note={n} {onpick} {onread} {navigate} picked={n.id === pickedId} tab={n.id === active ? 0 : -1} />
          </li>
        {/each}
      </ul>
    {/each}
  {/if}
</div>

<style>
  .rows { list-style: none; margin: 0; padding: 0; display: grid; }
  /* The one uppercase label style, 24px tall. */
  .day { margin: 0; padding: 0 var(--menu-row-pad); height: 24px; display: flex; align-items: center; font-size: var(--text-label); font-weight: 600; line-height: 1;
    letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .rows + .day { margin-top: var(--menu-gap); }
  /* A row that isn't there yet: the real row's height, icon box and text line. */
  .ph { display: grid; grid-template-columns: 16px minmax(0, 1fr); align-items: center; column-gap: 10px; height: 40px; padding: 0 32px 0 var(--menu-row-pad); }
  .ic { width: 16px; height: 16px; border-radius: var(--radius); }
  .ln { height: 10px; border-radius: var(--radius-sm); }
  @media (hover: none) and (pointer: coarse) { .ph { height: 48px; } }
</style>
