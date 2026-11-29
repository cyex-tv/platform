<script lang="ts">
  // Settings → Overview: every other tab as a card (what it covers and its current key values),
  // each card the link to its tab. The values load on their own and show a dash until they are
  // in; a failed one stays a dash.
  import { onMount } from 'svelte';
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import { MY_ORDERS, HIDDEN_LISTS } from '$lib/queries';
  import { editorsOf } from '$lib/profile/data.svelte';
  import { platformName } from '$lib/shell/account';
  import { motion, syncMotion } from '$lib/shell/motion.svelte';
  import { syncTheme, theme } from '$lib/shell/theme.svelte';
  import { session } from '$lib/tool/session.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loadPrefs, notePrefs } from './prefs.svelte';
  import { settingsSummary } from './settings';

  let hidden = $state<{ emotes: number; creators: number } | null>(null);
  let orders = $state<number | null>(null);
  let editors = $state<number | null>(null);

  onMount(() => {
    syncTheme();
    syncMotion();
    void loadPrefs();
    gql(HIDDEN_LISTS, {})
      .then((r) => (hidden = { emotes: r.hiddenEmotes.length, creators: r.hiddenCreators.length }))
      .catch(() => {});
    gql(MY_ORDERS, { page: 1, perPage: 1 })
      .then((r) => (orders = r.myOrders.total))
      .catch(() => {});
    const me = session.me?.id;
    if (me)
      editorsOf(me, true)
        .then((l) => (editors = l.length))
        .catch(() => {});
  });

  const cards = $derived(
    session.me
      ? settingsSummary(session.me.id, {
          light: theme.light,
          motion: motion.pref,
          prefs: notePrefs.items,
          hidden,
          orders,
          platforms: [...new Set(session.me.identities.map((i) => platformName(i.platform)).filter((n): n is string => !!n))],
          editors,
        })
      : [],
  );
</script>

<svelte:head><title>Settings - cyex.tv</title></svelte:head>

<div class="narrow">
  <PageHead title="Overview" line="Your settings at a glance." />
  <ul class="cards">
    {#each cards as c (c.key)}
      <li>
        <a class="card" href={c.href}>
          <span class="top">
            <Icon name={c.icon} size={16} />
            <strong>{c.label}</strong>
            <span class="go" aria-hidden="true"><Icon name="chevron-right" size={14} /></span>
          </span>
          <span class="about">{c.about}</span>
          <dl>
            {#each c.values as v (v.label)}
              <div><dt>{v.label}</dt><dd class="ui-mono">{v.value}</dd></div>
            {/each}
          </dl>
        </a>
      </li>
    {/each}
  </ul>
</div>

<style>
  .cards { list-style: none; margin: 0; padding: 20px 0 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
  .card { display: grid; align-content: start; gap: 8px; height: 100%; padding: 14px 16px; border: 1px solid var(--border); border-radius: var(--radius);
    background: var(--surface); color: var(--text); text-decoration: none; transition: border-color var(--fast), background-color var(--fast); }
  .top { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .top > :global(svg) { flex: none; color: var(--muted); }
  .top strong { font-size: var(--t-ui); font-weight: 600; }
  .go { display: inline-flex; margin-left: auto; color: var(--dim); transition: translate var(--fast) var(--ease), color var(--fast); }
  .about { font-size: var(--t-small); color: var(--muted); line-height: 1.4; }
  dl { display: grid; gap: 2px; margin: 4px 0 0; padding-top: 8px; border-top: 1px solid var(--border); }
  dl div { display: flex; justify-content: space-between; gap: 12px; font-size: var(--t-small); }
  dt { color: var(--muted); }
  dd { margin: 0; min-width: 0; text-align: right; overflow-wrap: anywhere; }
  .card:focus-visible { outline-offset: 2px; }
  .card:active { opacity: .7; transition: none; }
  @media (hover: hover) and (pointer: fine) {
    .card:hover { border-color: var(--border-strong); background: var(--row-hover); }
    .card:hover .go { color: var(--text); translate: 2px 0; }
  }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .go { transition: none; } }
</style>
