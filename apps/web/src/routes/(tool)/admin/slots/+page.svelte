<script lang="ts">
  // Emote slots (slots.view, slots.manage; ADR 0103): how many emotes everyone's channel sets hold,
  // what subscribing and every subscribed month add, and the most that reaches. Three number boxes
  // with the API's ranges, checked as you type; beside them what subscribers get now and would get,
  // and how many sets a change raises (emoteSlotPreview, asked as you stop typing). Slots only ever
  // go up, so saving asks first and says what it does (setEmoteSlotSettings, audited).
  import { gql } from '$lib/api';
  import { serverMessage } from '$lib/components/problem';
  import Dialog from '$lib/components/Dialog.svelte';
  import { count, date } from '$lib/format';
  import type { EmoteSlotPreviewQuery } from '$lib/gql/graphql';
  import { EMOTE_SLOT_PREVIEW, EMOTE_SLOT_SETTINGS, SET_EMOTE_SLOT_SETTINGS } from '$lib/queries';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { DEFAULT_SLOTS, monthsToMax, SLOT_KEYS, SLOT_RANGES, slotProblem, slotsAfter, slotsOf, type SlotKey, type SlotRules } from '$lib/sets/slots';
  import { setSlotRules } from '$lib/sets/slots-live.svelte';
  import Gate from '$lib/shop/Gate.svelte';
  import { parseRule } from '$lib/standing/rules';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';

  const editable = $derived(can('slots.manage'));
  const FIELDS: { key: SlotKey; label: string; hint: string }[] = [
    { key: 'base', label: 'Everyone starts with', hint: 'Emotes a channel set holds without a subscription.' },
    { key: 'step', label: 'Added per month', hint: 'On subscribing, and again after every subscribed month.' },
    { key: 'max', label: 'The most', hint: 'Subscribed months add nothing past this.' },
  ];

  type Saved = SlotRules & { updatedAt?: string | null; updatedBy?: { id: string; displayName: string } | null };
  type Impact = EmoteSlotPreviewQuery['emoteSlotPreview'];
  let saved = $state<Saved | null>(null);
  let boxes = $state(textOf(DEFAULT_SLOTS));
  let busy = $state(false);
  let error = $state('');
  let impact = $state<Impact | 'asking' | 'failed' | null>(null);
  let dialog = $state<Dialog>();

  function textOf(r: SlotRules): Record<SlotKey, string> {
    return { base: count(r.base), step: count(r.step), max: count(r.max) };
  }
  const L = loader(async ({ fetch }) => {
    const r = (await gql(EMOTE_SLOT_SETTINGS, {}, fetch)).emoteSlotSettings;
    saved = r;
    boxes = textOf(r);
    return r;
  });

  const values = $derived({ base: parseRule(boxes.base), step: parseRule(boxes.step), max: parseRule(boxes.max) });
  const problems = $derived(Object.fromEntries(SLOT_KEYS.map((k) => [k, slotProblem(k, values)])) as Record<SlotKey, string | null>);
  const next = $derived(SLOT_KEYS.every((k) => !problems[k]) ? (values as SlotRules) : null);
  const dirty = $derived(!!saved && SLOT_KEYS.some((k) => values[k] !== saved![k]));
  const lowered = $derived(!!saved && !!next && SLOT_KEYS.some((k) => next[k] < saved![k]));

  // What the boxes would raise, asked once they rest.
  $effect(() => {
    const input = dirty && next ? slotsOf(next) : null;
    impact = input ? 'asking' : null;
    if (!input) return;
    const ctl = new AbortController();
    const t = setTimeout(async () => {
      try {
        const r = await gql(EMOTE_SLOT_PREVIEW, { input }, (url, init) => fetch(url, { ...init, signal: ctl.signal }));
        if (!ctl.signal.aborted) impact = r.emoteSlotPreview;
      } catch {
        if (!ctl.signal.aborted) impact = 'failed';
      }
    }, 350);
    return () => {
      clearTimeout(t);
      ctl.abort();
    };
  });
  const things = (n: number, one: string) => `${count(n)} ${one}${n === 1 ? '' : 's'}`;
  const said = $derived.by(() => {
    if (!impact) return dirty ? '' : 'Change a number to see which sets it raises.';
    if (impact === 'asking') return 'Counting sets…';
    if (impact === 'failed') return 'Couldn’t count the sets. You can still save.';
    const kept = impact.kept ? ` ${things(impact.kept, 'set')} with a number of ${impact.kept === 1 ? 'its' : 'their'} own ${impact.kept === 1 ? 'stays' : 'stay'} as ${impact.kept === 1 ? 'it is' : 'they are'}.` : '';
    return impact.accounts ? `Raises ${things(impact.sets, 'set')} of ${things(impact.accounts, 'account')}.${kept}` : 'Raises no existing set.';
  });

  const months = (n: number) => (n === 1 ? '1 month' : n % 12 === 0 ? (n === 12 ? '1 year' : `${count(n / 12)} years`) : `${count(n)} months`);
  const ROWS: { label: string; of: (r: SlotRules) => string }[] = [
    { label: 'Not subscribed', of: (r) => count(r.base) },
    { label: 'On subscribing', of: (r) => count(slotsAfter(r, 0)) },
    ...[1, 6, 12, 24].map((m) => ({ label: `After ${months(m)}`, of: (r: SlotRules) => count(slotsAfter(r, m)) })),
    { label: 'The most is reached', of: (r) => (monthsToMax(r) ? months(monthsToMax(r)) : 'at once') },
  ];

  function ask(ev: SubmitEvent) {
    ev.preventDefault();
    if (busy || !dirty || !next || !editable) return;
    error = '';
    dialog?.open();
  }
  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    if (busy || !next) return;
    busy = true;
    error = '';
    try {
      const r = (await gql(SET_EMOTE_SLOT_SETTINGS, { input: slotsOf(next) })).setEmoteSlotSettings;
      saved = r.settings;
      boxes = textOf(r.settings);
      setSlotRules(r.settings);
      dialog?.close();
      notify(r.sets == null ? 'Emote slots saved. Existing sets are still being raised.' : r.sets ? `Emote slots saved. Raised ${things(r.sets, 'set')}.` : 'Emote slots saved.');
    } catch (e) {
      error = e instanceof Error && e.message ? e.message : serverMessage();
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Emote slots - Admin - cyex.tv</title></svelte:head>

<Gate permission="slots.view" any={['slots.manage']}>
  <Bar title="Emote slots">
    {#snippet actions()}
      {#if editable && L.data}
        {#if dirty}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={() => saved && (boxes = textOf(saved))}>Discard</button>{/if}
        <button class="ui-btn primary small" type="submit" form="slots-form" disabled={busy || !dirty || !next}>Save</button>
      {/if}
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading emote slots…">
    {#snippet children()}
      <form id="slots-form" class="slots" onsubmit={ask} novalidate>
        <fieldset class="group">
          <legend class="sr-only">Channel sets</legend>
          <div class="head" aria-hidden="true">Channel sets</div>
          <ul>
            {#each FIELDS as f (f.key)}
              {@const problem = problems[f.key]}
              {@const [min, max] = SLOT_RANGES[f.key].range({ ...DEFAULT_SLOTS, base: values.base ?? DEFAULT_SLOTS.base })}
              <li class="item" class:changed={!!saved && values[f.key] !== saved[f.key]}>
                <div class="row">
                  <span class="txt">
                    <label class="lbl" for="sl-{f.key}">{f.label}</label>
                    <span class="hint" id="sl-{f.key}-hint">{f.hint}</span>
                  </span>
                  <span class="box">
                    <input class="ui-input ui-mono num" id="sl-{f.key}" inputmode="numeric" autocomplete="off" maxlength="7" bind:value={boxes[f.key]} readonly={!editable} disabled={busy}
                      aria-invalid={problem ? 'true' : undefined} aria-describedby="sl-{f.key}-hint sl-{f.key}-range{problem ? ` sl-${f.key}-err` : ''}" />
                    <span class="unit" aria-hidden="true">slots</span>
                    <span class="sr-only" id="sl-{f.key}-range">{count(min)} to {count(max)}</span>
                  </span>
                </div>
                {#if problem}<span class="ui-error" id="sl-{f.key}-err">{problem}</span>{/if}
              </li>
            {/each}
          </ul>
          <p class="effect" role="status">{said}</p>
        </fieldset>

        <section class="sum" aria-labelledby="sl-sum-h">
          <div class="head"><h2 class="adm-label" id="sl-sum-h">What people get</h2></div>
          <table>
            <thead><tr><th scope="col">Subscribed</th><th scope="col">Now</th><th scope="col">New</th></tr></thead>
            <tbody>
              {#each ROWS as r (r.label)}
                {@const was = saved ? r.of(saved) : ''}
                {@const now = next ? r.of(next) : ''}
                <tr><th scope="row">{r.label}</th><td class="was">{was}</td><td class="now" class:up={now !== was}>{now || '–'}</td></tr>
              {/each}
            </tbody>
          </table>
          <p class="ui-hint meta">
            Sets still at their account’s number move up with it. Sets given another number by hand keep it. Nobody loses slots: lower numbers only count for what people unlock from then on.
            {#if saved?.updatedAt}Last changed {date(saved.updatedAt)}{#if saved.updatedBy}{' by '}<bdi>{saved.updatedBy.displayName}</bdi>{/if}.{/if}
          </p>
          {#if !editable}<p class="ui-hint meta">Requires the “Change emote slots” permission to change.</p>{/if}
        </section>
      </form>
    {/snippet}
  </LoadGate>
</Gate>

<Dialog bind:this={dialog} title="Change emote slots for everyone?" {busy} onsubmit={save}>
  {#if next && saved}
    <p class="lead">Everyone starts with {count(next.base)} slots. Subscribing adds {count(next.step)}, and every subscribed month {count(next.step)} more, up to {count(next.max)}.</p>
    <p class="lead">{said} Slots people have can’t be taken back later{lowered ? ', so the lower numbers don’t change sets that are already above them' : ''}.</p>
  {/if}
  <p class="ui-error err" role="alert">{error}</p>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => dialog?.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>{busy ? 'Saving…' : 'Save for everyone'}</button>
  {/snippet}
</Dialog>

<style>
  .slots { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(360px, 100%), 1fr)); gap: 16px 32px; align-items: start; margin: 0; }
  /* The Standing page's look: flat groups, an uppercase head, label and box rows with hairlines. */
  .group { margin: 0 0 16px; padding: 0 0 8px; border: 0; background: none; min-width: 0; break-inside: avoid; }
  .head { display: flex; align-items: center; min-height: 36px; padding: 0; margin-bottom: 2px;
    border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  ul { list-style: none; margin: 0; padding: 0; }
  .item { display: grid; gap: 2px; padding: 4px 0; border-bottom: 1px solid var(--border); }
  /* A changed box is filled, a little past its text, so the edits stand out before Save and nothing moves. */
  .item.changed { background: var(--row-hover); box-shadow: -8px 0 0 var(--row-hover), 8px 0 0 var(--row-hover); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; font-size: var(--t-small); }
  .txt { display: grid; gap: 1px; min-width: 0; }
  .lbl { cursor: pointer; }
  .item.changed .lbl { font-weight: 600; }
  .hint { font-size: var(--t-fine); color: var(--dim); }
  .box { display: inline-flex; align-items: center; gap: 6px; flex: none; }
  .num { width: 84px; height: var(--ctl-s); min-height: var(--ctl-s); padding: 0 8px; text-align: right; }
  .num[readonly] { color: var(--muted); }
  .unit { font-size: var(--t-fine); color: var(--dim); }
  .ui-error { font-size: 12px; text-align: right; }
  .sum { display: grid; gap: 6px; max-width: 760px; }
  .effect { min-height: 3.1em; margin: 10px 0 0; font-size: var(--t-small); line-height: 1.55; color: var(--muted); }
  table { width: 100%; border-collapse: collapse; font-size: var(--t-small); }
  th, td { height: 36px; padding: 0; border-bottom: 1px solid var(--border); text-align: right; font-variant-numeric: tabular-nums; }
  th { font-weight: 400; color: var(--muted); }
  thead th { font-size: var(--t-fine); color: var(--dim); }
  th:first-child { text-align: left; }
  td.was { width: 96px; color: var(--dim); }
  td.now { width: 96px; }
  td.up { font-weight: 600; }
  .lead { margin: 0 0 8px; font-size: var(--t-small); line-height: 1.55; }
  .err { margin: 0; min-height: 1.4em; }
  .meta { margin: 0; }
  :global(html[data-input='touch']) .row { min-height: 48px; }
  :global(html[data-input='touch']) .num { height: var(--ctl-h); }
</style>
