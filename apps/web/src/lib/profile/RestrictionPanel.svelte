<script lang="ts">
  // Your own running restrictions, on your own profile only. Asked in the browser; for nearly
  // everyone the answer is empty and nothing is drawn or kept free for it.
  import { untrack } from 'svelte';
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import type { MyRestrictionsQuery, OwnRestrictionKind } from '$lib/gql/graphql';
  import { MY_RESTRICTIONS } from '$lib/queries/staff-messages';
  import { endTime } from './restriction';
  import RestrictionCountdown from './RestrictionCountdown.svelte';

  const WHAT: Record<`${OwnRestrictionKind}`, string> = {
    UPLOADS: 'Uploads',
    TICKETS: 'Reports and tickets',
    BUG_REPORTS: 'Bug reports',
    AVATARS: 'Profile pictures',
    OFFLINE_SCREENS: 'Offline screens',
  };

  type Row = MyRestrictionsQuery['myRestrictions'][number] & { at: number | null; ticking: boolean };
  let rows = $state<Row[]>([]);
  // Ran out while the page was open: gone, even if the API's clock still has it for a moment.
  const over = new Set<string>();
  const key = (r: { kind: string; endsAt?: string | null }) => `${r.kind} ${r.endsAt ?? ''}`;
  let asked = 0;
  let gone = false;

  async function load() {
    const mine = ++asked;
    try {
      const r = await gql(MY_RESTRICTIONS, {});
      if (gone || mine !== asked) return;
      rows = (r.myRestrictions ?? [])
        .filter((x) => !over.has(key(x)))
        .map((x) => {
          const at = x.endsAt ? Date.parse(x.endsAt) : null;
          // Already past on arrival (this clock runs fast): the API says it runs, so show it, without a countdown.
          return { ...x, at, ticking: at !== null && at > Date.now() };
        });
    } catch {
      // Nothing to show is not an error worth a box: what was there stays.
    }
  }
  $effect(() => {
    gone = false;
    untrack(() => void load());
    return () => (gone = true);
  });

  function ended(r: Row) {
    over.add(key(r));
    rows = rows.filter((x) => key(x) !== key(r));
    void load();
  }
</script>

{#if rows.length}
  <section class="held" aria-labelledby="held-h">
    <h2 id="held-h"><Icon name="lock" size={15} />Some features are paused for your account</h2>
    <ul>
      {#each rows as r (key(r))}
        <li>
          <span class="what">{WHAT[r.kind] ?? 'Another feature'}</span>
          <span class="when">
            {#if r.at !== null}
              <span>Until <time datetime={r.endsAt}>{endTime(r.at)}</time></span>
              {#if r.ticking}<RestrictionCountdown at={r.at} onend={() => ended(r)} />{/if}
            {:else}
              <span>Until staff lift it</span>
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .held { margin: 0 0 16px; padding: 12px 16px 4px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); }
  h2 { display: flex; align-items: center; gap: 8px; margin: 0 0 6px; font-size: var(--t-small); font-weight: 600; line-height: 1.4; color: var(--text); }
  h2 :global(svg) { flex: none; color: var(--dim); }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 16px; padding: 8px 0; font-size: var(--t-small); line-height: 1.4; }
  li + li { border-top: 1px solid var(--border); }
  .what { color: var(--text); font-weight: 500; }
  .when { display: grid; justify-items: end; margin-left: auto; text-align: right; color: var(--muted); font-size: var(--t-fine); font-variant-numeric: tabular-nums; }
</style>
