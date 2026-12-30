<script lang="ts">
  // The profile's About panel (the Inspector profile's right-hand side until an emote is picked).
  // Everything here is public and the same for every viewer (owner rule, 2026/11/20):
  //   Connections  each login in Twitch, Kick, Discord order, a link to its channel (Discord: its user ID, click to
  //                copy); on your own profile, a "Link <platform>" row for each one not linked yet;
  //   Editors      names only (never what they may do), ten at a time;
  // Connections and Editors are collapsed and opened on purpose, so an account at its 50 editors
  // keeps the panel as short as a new one; a block with nothing in it is left out. Rows have a fixed height.
  // Under Editors, for whoever may manage them (the owner, editors holding EDITORS, staff with
  // editors.manage_any), a Manage editors button (`manage`, owner rule 2026/12/22): Settings → Editors
  // for the owner, /users/<id>/editors for the others. Nobody else sees it.
  import { page } from '$app/state';
  import { linkUrl } from '$lib/api';
  import { useCopied } from '$lib/clipboard.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, wantLooks } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import { platformIcon, platformName } from '$lib/shell/account';
  import type { PublicProfile } from './data.svelte';
  import { connectionUrl, inPlatformOrder, missingPlatforms } from './public';
  import { EDITORS_STEP, moreText, shown, showing } from './scale';

  /** `mine`: this is the signed-in owner's own profile (it lists the platforms not linked yet). */
  type Props = { accountId: string; profile: PublicProfile | null; manage?: string | null; mine?: boolean };
  let { accountId, profile, manage = null, mine = false }: Props = $props();

  const connections = $derived(profile?.identities ?? []);
  const active = $derived(profile?.activeSets ?? []);
  const editors = $derived(profile?.editors ?? []);
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  // A channel showing a set whose login isn't among the connections still gets its row.
  const orphans = $derived(active.filter((a) => !connections.some((c) => c.platform === a.platform && same(c.login, a.login))));
  // One list, Twitch, Kick, Discord (owner, 2026/12/22); only a Discord one carries its user ID.
  const rows = $derived(
    inPlatformOrder([
      ...connections.map((c) => ({ platform: c.platform, login: c.login, userId: c.platformUserId ?? null })),
      ...orphans.map((a) => ({ platform: a.platform, login: a.login, userId: null })),
    ]),
  );
  const linked = $derived(rows.length);
  // On your own profile, the platforms not linked yet get a "Link" row in their own place in that
  // order (Twitch and Discord linked: Kick sits between them); the link flow is the one Settings →
  // Account uses, and it returns here. They are not counted.
  const missing = $derived(mine ? missingPlatforms(connections) : []);
  const entries = $derived(
    inPlatformOrder([...rows.map((r) => ({ ...r, missing: false })), ...missing.map((platform) => ({ platform, login: '', userId: null, missing: true }))]),
  );
  const back = $derived(page.url.pathname);
  const copied = useCopied();

  let openConnections = $state(false);
  let openEditors = $state(false);
  let steps = $state(1);
  $effect(() => {
    void accountId;
    openConnections = false;
    openEditors = false;
    steps = 1;
  });
  const editorsShown = $derived(editors.slice(0, shown(editors.length, steps, EDITORS_STEP)));
  // Only the editors in view are asked for their paint.
  $effect(() => {
    if (openEditors) wantLooks(editorsShown.map((e) => e.id));
  });
  const ids = $props.id();
</script>

<div class="about">
  {#if linked || missing.length}
  <section class="block">
    <button class="dis" type="button" aria-expanded={openConnections} aria-controls="{ids}-conn" onclick={() => (openConnections = !openConnections)}>
        <span class="chev" class:on={openConnections} aria-hidden="true"><Icon name="chevron-right" size={14} /></span>
        <span class="label">Connections</span><span class="n">{count(linked)}</span>
      </button>
      <ul class="rows" id="{ids}-conn" aria-label="Connections" hidden={!openConnections}>
        {#each entries as c (c.platform + c.login)}
          {@const url = c.missing ? null : connectionUrl(c.platform, c.login)}
          {@const name = platformName(c.platform)}
          <li class="row">
            {#if c.missing}
              <a class="rowlink add" href={linkUrl(c.platform.toLowerCase() as 'twitch' | 'kick' | 'discord', back)}>
                <span class="plus"><Icon name={platformIcon(c.platform)} size={16} /><i aria-hidden="true"><Icon name="plus" size={9} /></i></span>
                <span class="main"><span class="name">Link {name}</span></span>
              </a>
            {:else if url}
              <!-- The whole row opens the channel in a new tab (owner, 2026/12/22). -->
              <a class="rowlink" href={url} target="_blank" rel="noopener noreferrer" aria-label="{clean(c.login)} on {name}, opens in a new tab">
                <Icon name={platformIcon(c.platform)} size={16} />
                <span class="main"><span class="name"><bdi>{clean(c.login)}</bdi></span></span>
                <span class="plat">{name}</span>
              </a>
            {:else}
              <Icon name={platformIcon(c.platform)} size={16} />
              <span class="main">
                <span class="name"><span class="sr-only">{`${name}: `}</span><bdi>{clean(c.login)}</bdi></span>
                {#if c.userId}
                  <!-- Discord has no page, so its user ID is the second line; a click copies it. -->
                  <button class="sub id" type="button" aria-label="Copy Discord ID {c.userId}" onclick={() => copied.copy(c.userId!)}>
                    {#if copied.copied}Copied{:else if copied.failed}Copy failed{:else}{c.userId}{/if}
                  </button>
                {/if}
              </span>
              <span class="plat">{name}</span>
            {/if}
          </li>
        {/each}
      </ul>
  </section>
  {/if}

  {#if editors.length || manage}
  <section class="block">
      {#if editors.length}
      <button class="dis" type="button" aria-expanded={openEditors} aria-controls="{ids}-ed" onclick={() => (openEditors = !openEditors)}>
        <span class="chev" class:on={openEditors} aria-hidden="true"><Icon name="chevron-right" size={14} /></span>
        <span class="label">Editors</span><span class="n">{count(editors.length)}</span>
      </button>
      <div id="{ids}-ed" hidden={!openEditors}>
        <ul class="rows" aria-label="Editors">
          {#each editorsShown as e (e.id)}
            <li class="row">
              <Avatar src={e.avatar} name={clean(e.displayName)} size={24} />
              <span class="main"><a href="/users/{encodeURIComponent(e.id)}"><PaintedName name={e.displayName} paint={looks[e.id]?.paint} font={looks[e.id]?.fontId} color={looks[e.id]?.nameColor} /></a></span>
            </li>
          {/each}
        </ul>
        {#if editorsShown.length < editors.length}
          <div class="more">
            <span class="sub" aria-live="polite">{showing(editorsShown.length, editors.length)}</span>
            <button class="btn btn-s" type="button" onclick={() => steps++}>{moreText(editorsShown.length, editors.length, EDITORS_STEP)}</button>
          </div>
        {/if}
      </div>
      {/if}
      {#if manage}
        <a class="btn btn-s manage" href={manage}><Icon name="users" size={15} />Manage editors</a>
      {/if}
  </section>
  {/if}

  {#if !linked && !missing.length && !editors.length && !manage}<p class="none">Nothing public here yet.</p>{/if}
</div>

<style>
  p { margin: 0; }
  .about { display: grid; }
  .block { display: grid; min-width: 0; }
  .block + .block { padding-top: 8px; border-top: 1px solid var(--border); }
  .label { font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  /* A disclosure head: chevron, the word and how many; the list opens under it. */
  .dis { display: flex; align-items: center; gap: 6px; width: 100%; min-height: var(--ctl-s, 32px); margin: 0 -6px; padding: 0 6px; border: 0;
    border-radius: var(--radius); background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .dis .n { margin-left: auto; font-size: var(--t-small); color: var(--muted); font-variant-numeric: tabular-nums; }
  .dis[aria-expanded='true'] .label { color: var(--text); }
  .dis:focus-visible { outline-offset: -2px; }
  /* The line under an open list closes its last row, like the lines between the rows (owner, 2026/12/31). */
  .block:not(:last-child) > .dis[aria-expanded='false'] { margin-bottom: 4px; }
  .block:not(:last-child) > .rows { margin-bottom: 0; }
  .chev { display: inline-flex; color: var(--dim); transition: transform var(--fast) var(--ease); }
  .chev.on { transform: rotate(90deg); color: var(--accent-text); }
  .none { padding: 0 0 8px; font-size: var(--t-small); color: var(--muted); }

  .rows { list-style: none; margin: 0 0 8px; padding: 0; display: grid; }
  .rows[hidden] { display: none; }
  .row { display: flex; align-items: center; gap: 10px; height: 44px; min-width: 0; }
  .row + .row { border-top: 1px solid var(--border); }
  .row > :global(svg) { flex: none; color: var(--dim); }
  /* A row that is a link: the whole row, with the same height and gaps as one that is not. */
  .rowlink { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; height: 100%; color: inherit; text-decoration: none; border-radius: var(--radius); }
  .rowlink:focus-visible { outline-offset: -2px; }
  .rowlink:active { background: var(--row-hover); }
  .rowlink > :global(svg) { flex: none; color: var(--dim); }
  .name { font-weight: 600; color: var(--text); }
  /* The platform's icon dimmed, with a small plus at its corner: not linked yet. */
  .plus { position: relative; display: inline-flex; flex: none; color: var(--dim); opacity: .7; }
  .plus i { position: absolute; right: -5px; bottom: -4px; display: grid; place-items: center; width: 12px; height: 12px; border-radius: 50%; background: var(--bg, var(--surface)); color: var(--accent-text); }
  .add .name { font-weight: 500; color: var(--muted); }
  .id { justify-self: start; max-width: 100%; padding: 0; border: 0; background: none; font-family: var(--font-mono); font-variant-numeric: tabular-nums; text-align: left; cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .id:active { color: var(--text); }
  .main { flex: 1; display: grid; min-width: 0; line-height: 1.3; font-size: var(--t-small); }
  .main > a, .main > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .main a { color: var(--text); font-weight: 600; }
  .sub { font-size: var(--t-fine); color: var(--muted); }
  .plat { flex: none; font-size: var(--t-fine); color: var(--dim); }
  /* Under the Editors disclosure (open or not), its own row: the full width of the panel. */
  .manage { justify-content: center; margin: 4px 0 8px; }
  .more { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 8px 0; border-top: 1px solid var(--border); }

  @media (hover: hover) {
    .dis:hover { background: var(--row-hover); }
    .main a:hover { text-decoration: underline; text-underline-offset: 3px; }
    .rowlink:hover { background: var(--row-hover); }
    .id:hover { color: var(--text); }
  }
  :global(html[data-input='touch']) .dis { min-height: 44px; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .chev { transition: none; } }
</style>
