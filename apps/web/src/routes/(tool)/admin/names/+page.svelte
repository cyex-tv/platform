<script lang="ts">
  // Name rules (names.settings): which scripts new emote names may use. Emote names take letters
  // of every script, digits and a short list of symbols; here staff switch single scripts off for
  // a while (only new names, renames and aliases are held to it; names already given stay). One
  // row per script with its sample and a switch; at least one stays on. Save sends the switched-off
  // list (setNameScripts) and applies at once; Discard puts back what is saved. Without the
  // permission the page reads the same, switches off.
  import { gql } from '$lib/api';
  import { date } from '$lib/format';
  import { NAME_RULES, SET_NAME_SCRIPTS } from '$lib/queries';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { setNameRules, type NameRules } from '$lib/name-rules.svelte';

  const editable = can('names.settings');

  let saved = $state<NameRules | null>(null);
  /** The switches as set on the page, by script id: true is on. */
  let on = $state<Record<string, boolean>>({});
  let tried = $state(false);
  let busy = $state(false);

  function take(r: NameRules) {
    saved = r;
    on = Object.fromEntries(r.scripts.map((s) => [s.id, s.enabled]));
    tried = false;
  }

  const L = loader(async ({ fetch }) => {
    const r = await gql(NAME_RULES, {}, fetch);
    take(r.nameRules);
    return r;
  });

  const scripts = $derived(saved?.scripts ?? []);
  const blocked = $derived(scripts.filter((s) => !on[s.id]).map((s) => s.id));
  const offCount = $derived(blocked.length);
  const allOff = $derived(scripts.length > 0 && offCount === scripts.length);
  const dirty = $derived(scripts.some((s) => s.enabled !== !!on[s.id]));
  const problem = $derived(allOff ? 'At least one script has to stay on.' : '');
  const symbols = $derived([...(saved?.symbols ?? '')].join(' '));

  function discard() {
    if (saved) take(saved);
  }

  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    tried = true;
    if (busy || !dirty || allOff || !editable) return;
    busy = true;
    try {
      const r = (await gql(SET_NAME_SCRIPTS, { blocked })).setNameScripts;
      take(r);
      setNameRules(r);
      notify('Name rules saved. They apply now.');
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Name rules - Admin - cyex.tv</title></svelte:head>

<Bar title="Name rules" count={saved ? (offCount ? `${offCount} off` : 'All on') : null}>
  {#snippet actions()}
    {#if editable && L.data}
      {#if dirty}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={discard}>Discard</button>{/if}
      <button class="ui-btn primary small" type="submit" form="names-form" disabled={busy || !dirty}>Save</button>
    {/if}
  {/snippet}
</Bar>

<LoadGate source={L} label="Loading name rules…">
  {#snippet children()}
    <form id="names-form" class="names" onsubmit={save} novalidate>
      <fieldset class="group" aria-describedby={problem && (tried || dirty) ? 'names-err' : undefined}>
        <legend class="sr-only">Scripts</legend>
        <div class="head" aria-hidden="true"><span>Script</span><span>On</span></div>
        <ul>
          {#each scripts as s (s.id)}
            {@const changed = s.enabled !== !!on[s.id]}
            <li class="item" class:changed class:off={!on[s.id]}>
              <label class="row" for="nm-{s.id}">
                <span class="txt">
                  <span class="lbl">{s.name}</span>
                  <span class="sample" lang="und" dir="auto">{s.sample}</span>
                </span>
                <input class="ui-switch" type="checkbox" role="switch" id="nm-{s.id}" bind:checked={on[s.id]} disabled={!editable || busy} />
              </label>
            </li>
          {/each}
        </ul>
      </fieldset>
      {#if problem && (tried || dirty)}<p class="ui-error" id="names-err" role="alert">{problem}</p>{/if}

      <section class="sum" aria-labelledby="nm-sum-h">
        <h2 class="adm-label" id="nm-sum-h">What names may use</h2>
        <p class="said">Letters of the scripts switched on, digits of any script, and <span class="ui-mono">{symbols}</span>. No spaces, emoji or other symbols; 1 to 100 characters.</p>
        <p class="ui-hint meta">
          {#if saved?.updatedAt}Last changed {date(saved.updatedAt)}{#if saved.updatedBy}{' by '}<bdi>{saved.updatedBy.displayName}</bdi>{/if}.{/if}
          Switching a script off blocks new names, renames and aliases in it at once. Names already given stay.
        </p>
        {#if !editable}<p class="ui-hint">Requires the “Tune name rules” permission to change.</p>{/if}
      </section>
    </form>
  {/snippet}
</LoadGate>

<style>
  .names { display: grid; gap: 16px; margin: 0; }
  .group { margin: 0; padding: 0; border: 0; min-width: 0; }
  .head { display: flex; align-items: center; justify-content: space-between; min-height: 36px; padding-right: 4px;
    border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  /* Columns, not a grid: each script is one short row. */
  ul { list-style: none; margin: 0; padding: 0; columns: 300px; column-gap: 28px; }
  .item { break-inside: avoid; border-bottom: 1px solid var(--border); }
  /* A changed switch is filled, a little past its text, so the edits stand out before Save and nothing moves. */
  .item.changed { background: var(--row-hover); box-shadow: -8px 0 0 var(--row-hover), 8px 0 0 var(--row-hover); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; font-size: var(--t-small); cursor: pointer; }
  .txt { display: grid; gap: 1px; min-width: 0; }
  .item.changed .lbl { font-weight: 600; }
  .sample { text-align: left; font-size: var(--t-fine); color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .item.off .lbl { color: var(--muted); }
  .row:has(input:disabled) { cursor: default; }
  .sum { display: grid; gap: 6px; max-width: 760px; padding-top: 12px; border-top: 1px solid var(--border); }
  .said { margin: 0; font-size: var(--t-small); line-height: 1.55; color: var(--text); overflow-wrap: anywhere; }
  .meta { margin: 0; }
  .ui-error { margin: 0; }
  :global(html[data-input='touch']) .row { min-height: 48px; }
</style>
