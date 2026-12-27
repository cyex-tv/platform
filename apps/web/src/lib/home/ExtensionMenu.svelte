<script lang="ts">
  // The extension box's button: a menu of the two stores (stores.ts), each row opening
  // its listing in a new tab, with the browser's logo and the version live there. The browser the page is open
  // in leads and says so.
  import { onMount } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { STORES, storeFor, type StoreKey } from './stores';
  import { refreshVersions, versions } from './store-versions.svelte';

  let open = $state(false);
  let mine = $state<StoreKey | null>(null);
  onMount(() => {
    mine = storeFor(navigator.userAgent);
    void refreshVersions();
  });

  const list = $derived(mine ? [...STORES].sort((a, b) => Number(b.key === mine) - Number(a.key === mine)) : STORES);
</script>

<Popover label="Get the extension" kind="disclosure" width="336px" dense bind:open>
  {#snippet trigger(props)}
    <button class="btn btn-s" type="button" {...props}>Get the extension <span class="chev" class:open><Icon name="chevron-down" size={16} /></span></button>
  {/snippet}
  <ul class="stores">
    {#each list as s, i (s.key)}
      <li style:--i={i}>
        <a href={s.url} target="_blank" rel="noopener" onclick={() => (open = false)}>
          <img src={s.logo} alt="" width="32" height="32" />
          <span class="text">
            <span class="name">{s.browser}{#if s.key === mine}<span class="mine">Your browser</span>{/if}</span>
            <span class="store">{s.store}<span class="sr-only"> (opens in a new tab)</span></span>
          </span>
          <span class="version"><span class="sr-only">Version </span>{versions[s.key]}</span>
          <span class="go"><Icon name="arrow-up-right" size={16} /></span>
        </a>
      </li>
    {/each}
  </ul>
  <p class="also">Edge, Brave and Opera use the Chrome version.</p>
</Popover>

<style>
  .chev { display: inline-flex; transition: rotate var(--fast) var(--ease); }
  .chev.open { rotate: 180deg; }
  .stores { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; }
  .stores li { animation: in .24s var(--ease) both; animation-delay: calc(var(--i) * 40ms); }
  @keyframes in { from { opacity: 0; transform: translateY(-6px); } }
  a { display: grid; grid-template-columns: 32px minmax(0, 1fr) auto 16px; align-items: center; gap: 14px; min-height: 64px; padding: 0 14px;
    border-radius: var(--radius); color: var(--text); text-decoration: none; transition: background-color var(--fast); }
  a:focus-visible { outline-offset: -2px; }
  a:active { opacity: .6; transition: none; }
  img { display: block; width: 32px; height: 32px; object-fit: contain; }
  .text { display: grid; gap: 3px; min-width: 0; }
  .name { display: flex; align-items: center; gap: 8px; font-size: 15px; font-weight: 600; line-height: 1.2; }
  .mine { padding: 2px 6px; border-radius: var(--radius); background: var(--accent-dim); color: var(--accent-text); font-size: 11px; font-weight: 500; line-height: 1.3; white-space: nowrap; }
  .store { color: var(--dim); font-size: 12.5px; line-height: 1.3; }
  .version { color: var(--muted); font-size: 13px; font-variant-numeric: tabular-nums; }
  .go { display: inline-flex; color: var(--dim); transition: color var(--fast), translate var(--fast) var(--ease); }
  .also { margin: 4px 0 0; padding: 10px 14px 8px; border-top: 1px solid var(--border); color: var(--dim); font-size: 12px; line-height: 1.4; }
  @media (hover: hover) {
    a:hover { background: var(--row-hover); }
    a:hover .go { color: var(--text); translate: 2px 0; }
  }
  @media (prefers-reduced-motion: reduce) { .stores li { animation: none; } .chev, .go { transition: none; } }
  :global(html[data-motion='reduce']) .stores li { animation: none; }
</style>
