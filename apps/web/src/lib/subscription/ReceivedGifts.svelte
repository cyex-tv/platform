<script lang="ts">
  // Gifts you were given: who gave each ("Gifted by Ana", or "Anonymous gift"), the length, and when
  // its time runs. A gift waiting behind other time says when it starts.
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean, dateTime } from '$lib/format';
  import type { ReceivedGift } from '$lib/queries';
  import { giftLength } from './hub';

  let { gifts }: { gifts: ReceivedGift[] } = $props();
  const STATE: Record<ReceivedGift['state'], string> = { RUNNING: 'Running', QUEUED: 'Queued', ENDED: 'Ended', REFUNDED: 'Refunded' };
  // The API leaves the times out for a gift whose days never ran (refunded before they started).
  const at = (iso: string | null | undefined) => (iso ? dateTime(iso) : '');
  const when = (g: ReceivedGift) =>
    g.state === 'QUEUED' ? `Starts ${at(g.startsAt)}, ends ${at(g.endsAt)}` : g.state === 'RUNNING' ? `Until ${at(g.endsAt)}` : g.state === 'ENDED' ? `Ended ${at(g.endsAt)}` : 'Taken back';
</script>

<ul class="gifts">
  {#each gifts as g (g.id)}
    <li class:off={g.state === 'ENDED' || g.state === 'REFUNDED'}>
      {#if g.from && !g.anonymous}<Avatar src={g.from.avatar} name={g.from.displayName} size={28} />{:else}<span class="anon" aria-hidden="true"><Icon name="gift" size={16} /></span>{/if}
      <span class="txt">
        <span class="by">{#if g.from && !g.anonymous}Gifted by <bdi>{clean(g.from.displayName)}</bdi>{:else}Anonymous gift{/if}<span class="len">· {giftLength(g.kind)}</span></span>
        <span class="when ui-num">{when(g)}</span>
      </span>
      <span class="state">{STATE[g.state]}</span>
    </li>
  {/each}
</ul>

<style>
  .gifts { list-style: none; margin: 0; padding: 0; display: grid; }
  li { display: flex; align-items: center; gap: 10px; min-height: 52px; padding: 6px 0; border-top: 1px solid var(--border); }
  li:first-child { border-top: 0; }
  .anon { flex: none; display: inline-grid; place-items: center; box-sizing: border-box; width: 28px; height: 28px; overflow: hidden; border-radius: 50%; background: var(--surface-2); border: 1px solid var(--border); color: var(--muted); }
  .txt { flex: 1; min-width: 0; display: grid; line-height: 1.35; }
  .by { font-size: var(--t-small); font-weight: 600; overflow-wrap: anywhere; }
  .len { margin-inline-start: 6px; font-weight: 400; color: var(--muted); }
  .when { font-size: var(--t-fine); color: var(--muted); }
  .state { flex: none; font-size: var(--t-fine); color: var(--muted); }
  .off .by { color: var(--muted); font-weight: 500; }
</style>
