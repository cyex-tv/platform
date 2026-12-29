<script lang="ts">
  // The sticky bar while multi-select is on: "n / 100 selected", Add to the target set, Select
  // all shown, Clear. Adding sends each emote with the same mutation the set editor uses, one
  // after another, with progress and a summary; a full set takes what fits. Over the cap, the
  // page passes a calm note that shows here for a few seconds. Signed out, Add asks you to sign in.
  import { fade, fly } from 'svelte/transition';
  import { ApiError, gql } from '$lib/api';
  import { EMOTE } from '$lib/queries';
  import type { SetItem } from './target.svelte';
  import { clean, count } from '$lib/format';
  import { dur } from '$lib/motion';
  import { bottomBar } from '$lib/tool/bottom-bars.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { setsHref } from '$lib/profile/rows';
  import { addState, plan, summary } from './bulk';
  import { CAP } from './selection';
  // Imported as `addTarget`: a binding called `target` breaks Vite's SSR transform of the dev-mode
  // `new.target` check, so the component couldn't be loaded in a test.
  import { free, target as addTarget } from './target.svelte';

  type Props = {
    items?: readonly SetItem[];
    ids: readonly string[];
    shown: number;
    signin: string;
    /** A note from the page (the cap), shown in place of the count until it clears. */
    note: string;
    onall: () => void;
    onclear: () => void;
    onexit: () => void;
    /** The ids that went into the set (or were there already), so the page can unpick them; returns the ids left picked. */
    onadded: (ids: string[]) => readonly string[];
  };
  let { ids, items = [], shown, signin, note, onall, onclear, onexit, onadded }: Props = $props();

  let run = $state<{ done: number; total: number } | null>(null);
  // The last summary, shown until the selection changes again.
  let result = $state<{ text: string; after: string } | null>(null);
  const said = $derived(result && result.after === ids.join() ? result.text : '');
  const set = $derived(addTarget.current);
  const byId = $derived(new Map(items.map((e) => [e.id, e])));
  const conflicts = $derived(ids.flatMap((id) => {
    const e = byId.get(id);
    return e && set?.here && !set.held.has(id) && set.slots.has(e.name) ? [e] : [];
  }));
  // Nothing can be planned before the set's emotes are here.
  const preview = $derived(set?.here ? plan(ids.filter((id) => !conflicts.some((e) => e.id === id)), set.held, free(set)) : null);
  const addNow = $derived(addState(ids.length, preview));

  $effect(() => {
    addTarget.ensure();
  });

  async function add() {
    const t = set;
    if (!t || !preview || run) return;
    const p = preview;
    const sent: string[] = [];
    const clashes = [...conflicts];
    let taken = clashes.length;
    let failed = 0;
    let why = '';
    let overflow = p.overflow.length;
    run = { done: 0, total: p.add.length };
    for (const [i, id] of p.add.entries()) {
      try {
        await addTarget.add(id, t, byId.get(id));
        sent.push(id);
      } catch (e) {
        const code = e instanceof ApiError ? e.code : '';
        if (code === 'name_taken') {
          taken += 1;
          // A selection may include an earlier page, or a name taken during this batch.
          const item = byId.get(id) ?? await gql(EMOTE, { id }).then((r) => r.emote).catch(() => null);
          if (item) clashes.push(item);
        } else if (code === 'already_in_set') taken += 1;
        else if (code === 'set_full') overflow += p.add.length - i;
        else {
          // At the limit on set edits the rest would be refused too.
          failed += code === 'rate_limited' ? p.add.length - i : 1;
          why = e instanceof ApiError ? e.message : '';
        }
        if (code === 'set_full' || code === 'rate_limited') break;
      }
      run = { done: i + 1, total: p.add.length };
    }
    run = null;
    const text = summary(clean(t.name), { added: sent.length, already: p.already.length, overflow, taken, failed, why });
    result = { text, after: onadded([...sent, ...p.already]).join() };
    if (clashes.length) addTarget.review(t, clashes, (id) => onadded([id]));
  }
</script>

<div class="bar" role="region" aria-label="Selection" use:bottomBar in:fly|global={{ y: 8, duration: dur(200) }} out:fade|global={{ duration: dur(120) }}>
  <p class="n" aria-live="polite">
    {#if run}Adding {count(run.done)} of {count(run.total)}…
    {:else if note}<span class="note">{note}</span>
    {:else if said}{said}
    {:else}<b>{count(ids.length)}</b> / {CAP} selected{/if}
  </p>
  <div class="acts">
    {#if !run && ids.length < Math.min(shown, CAP)}<button class="link" type="button" onclick={onall}>Select all shown</button>{/if}
    {#if ids.length && !run}<button class="link" type="button" onclick={onclear}>Clear</button>{/if}
    <button class="link" type="button" onclick={onexit} disabled={!!run}>Cancel</button>
    {#if !session.me && session.known}
      <a class="btn btn-s btn-primary" href={signin}>Sign in to add</a>
    {:else if session.me && addTarget.sets && !set}
      <a class="btn btn-s" href={setsHref(session.me.id)}>Create a set first</a>
    {:else if set?.failed}
      <button class="btn btn-s add" type="button" onclick={() => void addTarget.load(set).catch(() => {})}><span class="lbl">Couldn’t load <bdi>{clean(set.name)}</bdi>. Try again</span></button>
    {:else}
      <button class="btn btn-s btn-primary add" type="button" disabled={!ids.length || !!run || !preview || (!preview.add.length && !conflicts.length)} onclick={add}>
        <span class="lbl">
          {#if conflicts.length && !preview?.add.length}Review names in <bdi>{clean(set!.name)}</bdi>
          {:else if addNow === 'already'}Already in <bdi>{clean(set!.name)}</bdi>
          {:else if addNow === 'full'}<bdi>{clean(set!.name)}</bdi> is full
          {:else}Add {ids.length ? count(preview?.add.length ?? ids.length) : ''} to <bdi>{set ? clean(set.name) : 'set'}</bdi>{/if}
        </span>
      </button>
    {/if}
  </div>
</div>

<style>
  .bar { position: sticky; bottom: 12px; z-index: 5; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 8px 16px; margin-top: 16px; padding: 8px 8px 8px 16px; border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    background: var(--elevated-2); box-shadow: var(--shadow-pop); }
  .n { margin: 0; font-size: var(--t-nav); color: var(--muted); min-width: 0; font-variant-numeric: tabular-nums; }
  .n b { color: var(--text); font-weight: 700; }
  .note { color: var(--text); }
  .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-width: 0; }
  .add { max-width: 100%; min-width: 0; }
  /* Not pressable (nothing picked, full, already in): the quiet disabled look, not the accent. */
  .add:disabled { background: var(--surface); border-color: var(--border-strong); color: var(--muted); opacity: .5; cursor: not-allowed; }
  .add .lbl { min-width: 0; max-width: 28ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .link { min-height: 40px; padding: 0 4px; border: 0; background: none; color: var(--accent-text); font: inherit; font-size: var(--t-small); cursor: pointer; }
  .link:disabled { color: var(--dim); cursor: default; }
  @media (max-width: 639.98px) { .bar { bottom: 8px; padding-left: 12px; } .acts { width: 100%; justify-content: flex-end; } }
</style>
