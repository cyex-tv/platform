<script lang="ts">
  // The links of one section, oldest first: the version's picture, "version → original", the
  // season and who made the link, and on the right the score (red below 70), "1 of 2" once the
  // first approval is in, or the verdict in Decided. A click (or J and K) picks the one shown.
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { ready } from '$lib/emote';
  import { clean } from '$lib/format';
  import { isReported, scoreState, type Link } from './links';

  type Props = { items: Link[]; cur: string | null; onpick: (id: string) => void };
  let { items, cur, onpick }: Props = $props();
</script>

<ul class="queue" aria-label="Links">
  {#each items as l (l.id)}
    {@const s = scoreState(l.similarity)}
    <li>
      <button type="button" aria-current={l.id === cur ? 'true' : undefined} data-link={l.id} onclick={() => onpick(l.id)}>
        <span class="art">{#if l.version && ready(l.version)}<EmotePicture emote={l.version} shown={36} />{/if}</span>
        <span class="t">
          <b><bdi>{clean(l.version?.name ?? 'Deleted')}</bdi> → <bdi>{clean(l.original?.name ?? 'Deleted')}</bdi></b>
          <span>{clean(l.season.name)} · <bdi>{clean(l.creator?.displayName ?? 'Unknown')}</bdi></span>
        </span>
        <span class="adm-flags end">
          {#if l.state === 'REJECTED'}<span>Rejected</span>
          {:else if isReported(l)}<span class="warn">Reported</span>
          {:else if l.state === 'APPROVED'}<span class="ok">Linked</span>
          {:else if l.firstReviewer}<span class="on">1 of 2</span>
          {:else}<span class="adm-num" class:warn={s.low}>{l.similarity === null ? 'No score' : `${l.similarity}%`}</span>{/if}
        </span>
      </button>
    </li>
  {/each}
</ul>

<style>
  .queue { list-style: none; margin: 0; padding: 0; display: grid; }
  .queue li + li { border-top: 1px solid var(--border); }
  button { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 52px; padding: 6px 8px; border: 0; border-radius: 0; background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; transition: background-color var(--fast); }
  button[aria-current='true'] { background: var(--row-hover); box-shadow: inset 2px 0 0 var(--accent); }
  button[aria-current='true'] b { font-weight: 700; }
  button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { button:hover { background: var(--row-hover); } }
  :global(html[data-input='touch']) button { min-height: 56px; }
  .art { flex: none; display: inline-grid; place-items: center; width: 40px; height: 36px; }
  .art :global(img) { display: block; max-height: 36px; max-width: 40px; width: auto; height: auto; object-fit: contain; }
  .t { flex: 1; min-width: 0; display: grid; line-height: 1.3; }
  .t b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); font-weight: 600; }
  .t span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .end { flex: none; }
</style>
