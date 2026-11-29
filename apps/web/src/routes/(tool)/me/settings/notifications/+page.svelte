<script lang="ts">
  // Settings → Notifications, saved to your account: per kind, whether it notifies you at all
  // (off: cyex.tv doesn't keep it, so it isn't in the bell or the list either) and whether it pops
  // up while you are on the site. Hand-over requests and takedowns always notify. Each switch
  // saves on its own; a failed save puts it back.
  // The kinds are in categories. Each category folds (its header is a button; which ones are open
  // is remembered on this device, all open at first) and has a switch per column that turns every
  // kind in it on or off in one request: on when all are, off when none are, mixed (aria-checked
  // "mixed") when some are; a mixed one turns them all on.
  import { onMount } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import { groupChange, groupPrefs, groupState, type GroupState, type PrefColumn } from '$lib/account/prefs';
  import { loadPrefs, notePrefs, savePref, savePrefs } from '$lib/account/prefs.svelte';
  import { fail } from '$lib/tool/notices.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';

  const FOLDED_KEY = 'cyex.tv:notification-categories-folded';
  let folded = $state<string[]>([]);

  onMount(() => {
    try {
      const raw = JSON.parse(localStorage.getItem(FOLDED_KEY) ?? '[]');
      if (Array.isArray(raw)) folded = raw.filter((x): x is string => typeof x === 'string');
    } catch {
      // No storage (private window, blocked): everything open.
    }
    void loadPrefs(true);
  });

  function toggleFold(id: string) {
    folded = folded.includes(id) ? folded.filter((x) => x !== id) : [...folded, id];
    try {
      localStorage.setItem(FOLDED_KEY, JSON.stringify(folded));
    } catch {
      // Not remembered; it still folds for now.
    }
  }

  const groups = $derived(notePrefs.items ? groupPrefs(notePrefs.items) : []);

  async function change(el: HTMLInputElement, kind: string, what: PrefColumn) {
    const want = el.checked;
    try {
      await savePref(kind, { [what]: want });
    } catch (err) {
      fail(err);
    }
    // Whatever was saved (or not) is what shows.
    const now = notePrefs.items?.find((p) => p.kind === kind);
    if (now) el.checked = now[what];
  }

  async function changeGroup(el: HTMLInputElement, id: string, what: PrefColumn) {
    const before = groups.find((g) => g.id === id);
    if (!before) return;
    try {
      await savePrefs(groupChange(before.items, what));
    } catch (err) {
      fail(err);
    }
    // The switch shows what the kinds are now, saved or not.
    const now = groupPrefs(notePrefs.items ?? []).find((g) => g.id === id);
    if (now) paint(el, shown(groupState(now.items, what), what));
  }

  /** How a category switch looks: one whose kinds are all always on shows on. */
  const shown = (s: GroupState, what: PrefColumn): GroupState => (s === 'none' && what === 'notify' ? 'on' : s);
  function paint(el: HTMLInputElement, s: GroupState) {
    el.checked = s === 'on';
    el.indeterminate = s === 'mixed';
  }
  /** Keeps a category switch's checked and mixed look in step with its kinds. */
  function tri(el: HTMLInputElement, s: GroupState) {
    paint(el, s);
    return { update: (n: GroupState) => paint(el, n) };
  }
  const onCount = (items: { notify: boolean }[]) => items.filter((p) => p.notify).length;
</script>

<svelte:head><title>Notifications - cyex.tv</title></svelte:head>

<div class="narrow">
  <PageHead title="Notifications" line="What cyex.tv tells you about, and what pops up while you’re here. Saved to your account." />

  {#if notePrefs.items === null && notePrefs.error}
    <Problem cause="server" onretry={() => loadPrefs(true)} />
  {:else if notePrefs.items === null}
    <State kind="loading" title="Loading your settings…" />
  {:else}
    <div class="cols-row" aria-hidden="true"><span class="cols"><span>Notify</span><span>Pop up</span></span></div>
    {#each groups as g (g.id)}
      {@const open = !folded.includes(g.id)}
      {@const notify = groupState(g.items, 'notify')}
      {@const toast = groupState(g.items, 'toast')}
      {@const notifyLook = shown(notify, 'notify')}
      <section class="cat" aria-labelledby="cat-h-{g.id}">
        <div class="cat-head">
          <h2 class="cat-h" id="cat-h-{g.id}">
            <button type="button" class="fold" aria-expanded={open} aria-controls="cat-{g.id}" onclick={() => toggleFold(g.id)}>
              <span class="chev" class:open><Icon name="chevron-right" size={14} /></span>
              <span class="cat-l">{g.label}</span>
              <span class="cat-n">{onCount(g.items)} of {g.items.length} on</span>
            </button>
          </h2>
          <span class="switches">
            <label class="sw" title={notify === 'none' ? 'Always on' : undefined}>
              <span class="lab">All notify</span>
              <input
                class="ui-switch tri"
                type="checkbox"
                use:tri={notifyLook}
                aria-checked={notifyLook === 'mixed' ? 'mixed' : notifyLook === 'on'}
                disabled={notify === 'none' || notePrefs.saving !== null}
                aria-label="{g.label}: notify me for all{notify === 'mixed' ? ' (some are on)' : ''}"
                onchange={(e) => changeGroup(e.currentTarget, g.id, 'notify')}
              />
            </label>
            <label class="sw" title={toast === 'none' ? 'Turn Notify on first' : undefined}>
              <span class="lab">All pop up</span>
              <input
                class="ui-switch tri"
                type="checkbox"
                use:tri={toast}
                aria-checked={toast === 'mixed' ? 'mixed' : toast === 'on'}
                disabled={toast === 'none' || notePrefs.saving !== null}
                aria-label="{g.label}: pop up for all{toast === 'mixed' ? ' (some are on)' : ''}"
                onchange={(e) => changeGroup(e.currentTarget, g.id, 'toast')}
              />
            </label>
          </span>
        </div>
        <div class="cat-body" id="cat-{g.id}" hidden={!open}>
          {#each g.items as p (p.kind)}
            <div class="pref">
              <span class="what" id="k-{p.kind}">
                <strong>{p.label}</strong>
                <span class="hint">{p.hint}</span>
              </span>
              <span class="switches">
                <label class="sw" title={p.required ? 'Always on' : undefined}>
                  <span class="lab">Notify</span>
                  <input
                    class="ui-switch"
                    type="checkbox"
                    checked={p.notify}
                    disabled={p.required || notePrefs.saving !== null}
                    aria-describedby="k-{p.kind}"
                    aria-label="{p.label}: notify me{p.required ? ' (always on)' : ''}"
                    onchange={(e) => change(e.currentTarget, p.kind, 'notify')}
                  />
                </label>
                <label class="sw" title={!p.notify ? 'Turn Notify on first' : undefined}>
                  <span class="lab">Pop up</span>
                  <input
                    class="ui-switch"
                    type="checkbox"
                    checked={p.notify && p.toast}
                    disabled={!p.notify || notePrefs.saving !== null}
                    aria-describedby="k-{p.kind}"
                    aria-label="{p.label}: pop up"
                    onchange={(e) => change(e.currentTarget, p.kind, 'toast')}
                  />
                </label>
              </span>
            </div>
          {/each}
        </div>
      </section>
    {/each}
    <p class="foot">When a notification type is turned off, those events aren’t saved and won’t appear in your notifications.</p>
  {/if}
</div>

<style>
  .cols-row { display: flex; justify-content: flex-end; }
  .cols { display: flex; font-size: var(--t-fine); font-weight: 600; color: var(--muted); }
  .cols span { width: 64px; text-align: center; }
  .cat { border-top: 1px solid var(--border); }
  .cat-head { display: flex; align-items: center; gap: 16px; min-height: 52px; }
  .cat-h { flex: 1 1 auto; min-width: 0; margin: 0; font: inherit; }
  .fold { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 44px; padding: 0 8px 0 0; border: 0; border-radius: var(--radius);
    background: none; color: var(--text); text-align: left; cursor: pointer; }
  .fold:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .chev { display: grid; place-items: center; color: var(--muted); transition: rotate var(--fast) var(--ease); }
  .chev.open { rotate: 90deg; }
  .cat-l { font-size: var(--t-label, 12px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .cat-n { font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  @media (hover: hover) and (pointer: fine) { .fold:hover .cat-l, .fold:hover .chev { color: var(--text); } }
  .cat-body[hidden] { display: none; }
  .pref { display: flex; align-items: center; gap: 16px; min-height: 52px; padding: 10px 0; border-top: 1px solid var(--border); }
  .what { display: grid; gap: 2px; flex: 1 1 12rem; min-width: 0; padding-left: 22px; }
  .what strong { font-weight: 500; font-size: var(--t-ui); }
  .hint { font-size: var(--t-small); line-height: 1.45; color: var(--muted); text-wrap: pretty; }
  .switches { flex: none; display: flex; }
  .sw { display: grid; justify-items: center; width: 64px; cursor: pointer; }
  .sw:has(input:disabled) { cursor: default; }
  .sw input:disabled { opacity: .5; cursor: default; }
  /* Mixed: the knob in the middle of the track (position, not only colour). */
  .tri:indeterminate::before { background-image: linear-gradient(var(--muted), var(--muted)); background-size: 12px 2px; background-position: 50% 50%; }
  .tri:indeterminate::after { translate: 8px 0; box-shadow: 0 0 0 2px var(--border-strong); }
  .lab { display: none; font-size: var(--t-fine); color: var(--muted); }
  .foot { margin: 12px 0 0; padding-top: 12px; border-top: 1px solid var(--border); font-size: var(--t-small); color: var(--muted); }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .chev { transition: none; } }
  @media (forced-colors: active) { .tri:indeterminate::after { background: Highlight; } }
  /* Phones: the column heads go; each switch says what it is next to it. */
  @media (max-width: 639.98px) {
    .cols-row { display: none; }
    .cat-head, .pref { flex-wrap: wrap; }
    .switches { width: 100%; justify-content: flex-start; gap: 16px; }
    .cat-head { row-gap: 0; }
    .cat-head .switches { padding: 0 0 8px 22px; }
    .pref .switches { padding-left: 22px; }
    .sw { display: flex; align-items: center; gap: 8px; width: auto; min-height: 44px; }
    .lab { display: inline; white-space: nowrap; }
  }
</style>
