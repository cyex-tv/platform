<script lang="ts">
  // Pick one emote by name: a combobox with the header search's emote suggestions (QUICK_SEARCH, the
  // top matches, 150 ms after the last key, a newer request aborts the older), each with its picture.
  // Picking shows the emote with a Change button. An ARIA 1.2 combobox: the input owns the list, ↑ ↓
  // move the active row, Enter picks it (or the only row), Escape closes the list and only the list
  // (the next Escape is the caller's, e.g. a dialog's). The list is a popup over what follows the
  // field, so opening it moves nothing. `exclude` leaves emotes out (the one you pick for, say).
  // Picking moves focus to "Change" (the field is gone) and Change brings it back to the field.
  import { tick } from 'svelte';
  import { fetchWith, gql } from '$lib/api';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { ready, size } from '$lib/emote';
  import { clean } from '$lib/format';
  import type { QuickSearchQuery } from '$lib/gql/graphql';
  import { QUICK_SEARCH } from '$lib/queries';

  export type PickedEmote = QuickSearchQuery['quickSearch']['emotes'][number];
  type Props = {
    value: PickedEmote | null;
    /** The field's label. */
    label?: string;
    placeholder?: string;
    /** IDs that can't be picked: they are left out of the list. */
    exclude?: string[];
    disabled?: boolean;
    error?: string | null;
    /** What is typed in the field, for the caller's unsaved-changes question. */
    query?: string;
    /** Escape with no list open: the dialog around it decides (it may ask first). */
    onescape?: () => void;
    /** The results push the content below down instead of floating over it: for dialogs, whose
     * scrolling body would cut a floating list off; the upload form's column too. */
    inline?: boolean;
  };
  let { value = $bindable(), label = 'Emote', placeholder = 'Search by emote name', exclude = [], disabled = false, error = null, query = $bindable(''), onescape, inline = false }: Props = $props();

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
  let found = $state<PickedEmote[]>([]);
  let shownFor = $state('');
  let searching = $state(false);
  let failed = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let inflight: AbortController | null = null;

  const q = $derived(text.trim());
  const emotes = $derived(found.filter((e) => !exclude.includes(e.id)).slice(0, 6));
  const open = $derived(focused && !dismissed && !!q);
  const nothing = $derived(!!q && shownFor === q && !searching && !failed && !emotes.length);
  const activeId = $derived(open && active >= 0 && emotes[active] ? `${uid}-e-${emotes[active].id}` : undefined);

  $effect(() => {
    const query = q;
    clearTimeout(timer);
    active = -1;
    if (!query) {
      inflight?.abort();
      found = [];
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
        found = r.quickSearch.emotes;
      } catch {
        if (ctl.signal.aborted) return;
        found = [];
        failed = true;
      }
      shownFor = query;
      searching = false;
    }, 150);
    return () => clearTimeout(timer);
  });

  function pick(e: PickedEmote) {
    value = e;
    text = '';
    focused = false;
    // The field is replaced by the emote: keep focus where the caller is, on the way back.
    void tick().then(() => changeBtn?.focus());
  }
  async function change() {
    value = null;
    await tick();
    input?.focus();
  }

  /** The 28 px row's picture width, as the header search keeps it. */
  function shown(e: PickedEmote) {
    const s = size(e);
    return Math.min(56, Math.round((28 * s.width) / s.height));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (!emotes.length) return;
      e.preventDefault();
      dismissed = false;
      const n = emotes.length;
      active = active < 0 ? (e.key === 'ArrowDown' ? 0 : n - 1) : (active + (e.key === 'ArrowDown' ? 1 : -1) + n) % n;
    } else if (e.key === 'Enter') {
      if (e.isComposing) return;
      // Enter never submits the form around it from here: it picks the row, or does nothing.
      e.preventDefault();
      if (open && active >= 0 && emotes[active]) pick(emotes[active]);
      else if (open && emotes.length === 1 && shownFor === q) pick(emotes[0]);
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

<div class="ep">
  <span class="ui-label" id="{uid}-l">{label}</span>
  {#if value}
    <div class="picked" aria-labelledby="{uid}-l" role="group">
      <span class="art">
        {#if ready(value)}<EmotePicture emote={value} shown={shown(value)} eager />{/if}
      </span>
      <span class="who"><bdi class="nm">{clean(value.name)}</bdi>{#if value.owner}<span class="sub">by <bdi>{clean(value.owner.displayName)}</bdi></span>{/if}</span>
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
        {placeholder}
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
        <div class="list" class:inline id={listId} role="listbox" aria-label="Emotes" data-lenis-prevent>
          {#each emotes as e, i (e.id)}
            <!-- Mouse down is kept from blurring the field, so the click lands before the list goes. -->
            <div
              class="row"
              id="{uid}-e-{e.id}"
              role="option"
              tabindex="-1"
              aria-selected={i === active}
              onpointerdown={(ev) => ev.preventDefault()}
              onpointermove={() => (active = i)}
              onclick={() => pick(e)}
              onkeydown={() => {}}
            >
              <span class="art">
                {#if ready(e)}<EmotePicture emote={e} shown={shown(e)} />{/if}
              </span>
              <span class="name"><bdi>{clean(e.name)}</bdi></span>
              {#if e.owner}<span class="hint">by <bdi>{clean(e.owner.displayName)}</bdi></span>{/if}
            </div>
          {/each}
          {#if nothing}
            <p class="line">No emote found for “<bdi>{q}</bdi>”.</p>
          {:else if failed}
            <p class="line">Search isn’t available right now. Try again in a moment.</p>
          {:else if !emotes.length}
            <p class="line">Searching…</p>
          {/if}
        </div>
      {/if}
    </div>
    <p class="sr-only" role="status">{#if open && !searching && shownFor === q}{nothing ? 'No emotes found.' : failed ? 'Search isn’t available.' : `${emotes.length} ${emotes.length === 1 ? 'emote' : 'emotes'} found.`}{/if}</p>
  {/if}
  {#if error}<p class="ui-error" id="{uid}-e" role="alert">{error}</p>{/if}
</div>

<style>
  .ep { display: grid; gap: 6px; min-width: 0; }
  .picked { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 6px 8px 6px 10px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--surface); }
  .art { flex: none; display: inline-grid; place-items: center; min-width: 32px; height: 28px; }
  .art :global(img) { display: block; height: 28px; width: auto; max-width: 56px; object-fit: contain; }
  .who { flex: 1; min-width: 0; display: grid; line-height: 1.3; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-size: var(--t-ui); }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .anchor { position: relative; min-width: 0; }
  /* A popup under the field, over what follows it: nothing below moves when it opens or closes. */
  .list { position: absolute; inset-inline: 0; top: calc(100% + 4px); z-index: 5; box-shadow: var(--shadow-pop); max-height: 280px; overflow-y: auto; overscroll-behavior: contain; padding: var(--menu-pad); border: 1px solid var(--border-strong); border-radius: var(--radius-m); background: var(--surface); }
  .list.inline { position: static; margin-top: 4px; box-shadow: none; }
  .row { display: flex; align-items: center; gap: 10px; min-height: var(--menu-row-art); padding: 2px var(--menu-row-pad); border-radius: var(--radius-btn); font-size: var(--menu-text); cursor: pointer; }
  /* The active row: bold; no fill, border or bar. */
  .row[aria-selected='true'] .name { font-weight: 700; }
  .row[aria-selected='true'] .hint { color: var(--text); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .hint { margin-left: auto; padding-left: 12px; flex: none; max-width: 50%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--muted); }
  .line { margin: 0; padding: 6px var(--menu-row-pad) 8px; color: var(--muted); font-size: var(--t-fine); overflow-wrap: anywhere; }
  @media (hover: hover) { .row:hover .name { font-weight: 700; } }
  :global(html[data-input='touch']) .row { min-height: 48px; }
</style>
