<script lang="ts">
  import { platformLabel } from '$lib/shell/account';
  // Who gets the gift: a combobox with the header search's people suggestions (QUICK_SEARCH, the
  // top matches, 150 ms after the last key, a newer request aborts the older). Your own row is
  // there but can't be picked ("That's you"). Picking shows the person with a Change button. An
  // ARIA 1.2 combobox: the input owns the list, ↑ ↓ move the active row, Enter picks it, Escape
  // closes the list (and only the list, not the dialog around it; the next Escape is the dialog's).
  // The list is a popup over what follows the field, so opening it moves nothing: a click on the
  // length, the tick box or Continue lands where it was aimed. Picking moves focus to "Change"
  // (the field is gone), and Change brings it back to the field.
  import { tick } from 'svelte';
  import { fetchWith, gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import { clean } from '$lib/format';
  import type { QuickSearchQuery } from '$lib/gql/graphql';
  import { QUICK_SEARCH } from '$lib/queries';

  type Person = QuickSearchQuery['quickSearch']['users'][number];
  export type Picked = { id: string; displayName: string; login: string; platform: string; avatar: string | null };
  type Props = { label?: string; value: Picked | null; meId: string | null; disabled?: boolean; error?: string | null; /** What is typed in the field, for the caller's unsaved-changes question. */ query?: string; /** Escape with no list open: the dialog around it decides (it may ask first). */ onescape?: () => void };
  let { label = 'Gift to', value = $bindable(), meId, disabled = false, error = null, query = $bindable(''), onescape }: Props = $props();

  const uid = $props.id();
  const listId = `${uid}-list`;
  let input = $state<HTMLInputElement>();
  let changeBtn = $state<HTMLButtonElement>();
  let text = $state('');
  $effect(() => {
    query = text;
  });
  let focused = $state(false);
  let dismissed = $state(false);
  let active = $state(-1);
  let people = $state<Person[]>([]);
  let shownFor = $state('');
  let searching = $state(false);
  let failed = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let inflight: AbortController | null = null;

  const q = $derived(text.trim());
  const open = $derived(focused && !dismissed && !!q);
  const nothing = $derived(!!q && shownFor === q && !searching && !failed && !people.length);
  const activeId = $derived(open && active >= 0 && people[active] ? `${uid}-p-${people[active].account.id}` : undefined);

  $effect(() => {
    const query = q;
    clearTimeout(timer);
    active = -1;
    if (!query) {
      inflight?.abort();
      people = [];
      shownFor = '';
      searching = false;
      failed = false;
      return;
    }
    searching = true;
    failed = false;
    timer = setTimeout(async () => {
      inflight?.abort();
      const ctl = new AbortController();
      inflight = ctl;
      try {
        const r = await gql(QUICK_SEARCH, { query }, fetchWith(ctl.signal));
        if (ctl.signal.aborted) return;
        people = r.quickSearch.users.slice(0, 5);
      } catch {
        if (ctl.signal.aborted) return;
        people = [];
        failed = true;
      }
      shownFor = query;
      searching = false;
    }, 150);
    return () => clearTimeout(timer);
  });

  const isMe = (p: Person) => p.account.id === meId;

  function pick(p: Person) {
    if (isMe(p)) return;
    const ident = p.identities[0];
    value = { id: p.account.id, displayName: p.account.displayName, login: ident?.login ?? p.account.displayName, platform: ident?.platform ?? 'TWITCH', avatar: p.account.avatar ?? null };
    text = '';
    focused = false;
    // The field is replaced by the person: keep focus in the dialog, on the way back.
    void tick().then(() => changeBtn?.focus());
  }
  async function change() {
    value = null;
    await tick();
    input?.focus();
  }

  /** The next pickable row in a direction (your own row is skipped over). */
  function step(from: number, dir: 1 | -1): number {
    const n = people.length;
    if (!n) return -1;
    let i = from;
    for (let k = 0; k < n; k++) {
      i = i < 0 ? (dir === 1 ? 0 : n - 1) : (i + dir + n) % n;
      if (!isMe(people[i])) return i;
    }
    return -1;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (!people.length) return;
      e.preventDefault();
      dismissed = false;
      active = step(active, e.key === 'ArrowDown' ? 1 : -1);
    } else if (e.key === 'Enter') {
      if (e.isComposing) return;
      // Enter never submits the dialog from here: it picks the row, or does nothing.
      e.preventDefault();
      if (open && active >= 0 && people[active]) pick(people[active]);
      else if (open && people.length === 1 && !isMe(people[0]) && shownFor === q) pick(people[0]);
    } else if (e.key === 'Escape' && (open || onescape)) {
      e.preventDefault();
      e.stopPropagation();
      if (open) {
        dismissed = true;
        active = -1;
      } else onescape?.();
    }
  }
</script>

<div class="rp">
  <span class="ui-label" id="{uid}-l">{label}</span>
  {#if value}
    <div class="picked" aria-labelledby="{uid}-l" role="group">
      <Avatar src={value.avatar} name={value.displayName} size={28} />
      <span class="who"><bdi class="nm">{clean(value.displayName)}</bdi>{#if value.login}<span class="sub"><bdi>{clean(value.login)}</bdi> on {platformLabel(value.platform)}</span>{/if}</span>
      <button bind:this={changeBtn} class="ui-btn secondary small" type="button" {disabled} onclick={change}>Change</button>
    </div>
  {:else}
    <div class="anchor">
    <input
      bind:this={input}
      bind:value={text}
      class="ui-input"
      type="search"
      role="combobox"
      aria-labelledby="{uid}-l"
      aria-expanded={open}
      aria-controls={listId}
      aria-activedescendant={activeId}
      aria-autocomplete="list"
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={error ? `${uid}-e` : undefined}
      placeholder="Search by name or login"
      autocomplete="off"
      autocapitalize="none"
      spellcheck="false"
      maxlength="100"
      {disabled}
      onfocus={() => {
        focused = true;
        dismissed = false;
      }}
      onblur={() => (focused = false)}
      oninput={() => (dismissed = false)}
      {onkeydown}
    />
    {#if open}
      <div class="list" id={listId} role="listbox" aria-label="People">
        {#each people as p, i (p.account.id)}
          {@const me = isMe(p)}
          <!-- Mouse down is kept from blurring the field, so the click lands before the list goes. -->
          <div
            class="row"
            id="{uid}-p-{p.account.id}"
            role="option"
            tabindex="-1"
            aria-selected={i === active}
            aria-disabled={me ? 'true' : undefined}
            onpointerdown={(e) => e.preventDefault()}
            onpointermove={() => (active = me ? -1 : i)}
            onclick={() => pick(p)}
            onkeydown={() => {}}
          >
            <Avatar src={p.account.avatar} name={p.account.displayName} size={28} />
            <span class="label"><bdi>{clean(p.account.displayName)}</bdi></span>
            <span class="hint">{#if me}That’s you{:else if p.identities[0]}<bdi>{clean(p.identities[0].login)}</bdi> on {platformLabel(p.identities[0].platform)}{/if}</span>
          </div>
        {/each}
        {#if nothing}
          <p class="line">No one found for “<bdi>{q}</bdi>”. They need to have signed in to cyex.tv once.</p>
        {:else if failed}
          <p class="line">Search isn’t available right now. Try again in a moment.</p>
        {:else if !people.length}
          <p class="line">Searching…</p>
        {/if}
      </div>
    {/if}
    </div>
    <p class="sr-only" role="status">{#if open && !searching && shownFor === q}{nothing ? 'No people found.' : failed ? 'Search isn’t available.' : `${people.length} ${people.length === 1 ? 'person' : 'people'} found.`}{/if}</p>
  {/if}
  {#if error}<p class="ui-error" id="{uid}-e" role="alert">{error}</p>{/if}
</div>

<style>
  .rp { display: grid; gap: 6px; min-width: 0; }
  .picked { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 6px 8px 6px 10px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--surface); }
  .who { flex: 1; min-width: 0; display: grid; line-height: 1.3; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-size: var(--t-ui); }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .anchor { position: relative; min-width: 0; }
  /* A popup under the field, over what follows it: nothing below moves when it opens or closes. */
  .list { position: absolute; inset-inline: 0; top: calc(100% + 4px); z-index: 5; box-shadow: var(--shadow-pop); max-height: 232px; overflow-y: auto; overscroll-behavior: contain; padding: var(--menu-pad); border: 1px solid var(--border-strong); border-radius: var(--radius-m); background: var(--surface); }
  .row { display: flex; align-items: center; gap: 10px; min-height: var(--menu-row-art); padding: 2px var(--menu-row-pad); border-radius: var(--radius-btn); font-size: var(--menu-text); cursor: pointer; }
  .row[aria-selected='true'] .label { font-weight: 700; }
  .row[aria-disabled='true'] { cursor: not-allowed; color: var(--dim); }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .hint { margin-left: auto; padding-left: 12px; flex: none; max-width: 55%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--muted); }
  .row[aria-disabled='true'] .hint { color: var(--dim); }
  .line { margin: 0; padding: 6px var(--menu-row-pad) 8px; color: var(--muted); font-size: var(--t-fine); overflow-wrap: anywhere; }
  @media (hover: hover) { .row:not([aria-disabled='true']):hover .label { font-weight: 700; } }
  :global(html[data-input='touch']) .row { min-height: 48px; }
</style>
