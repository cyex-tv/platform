<script lang="ts">
  // The site's date field, in place of <input type="date"> and <input type="datetime-local">. The
  // value is the string the native field had (`YYYY-MM-DD`, or `YYYY-MM-DDTHH:mm` with
  // type="datetime-local"), so bindings and checks don't change. It reads as a .ui-input: a
  // calendar icon, the value in the cyex format (2026/12/22 14:30) or the placeholder dimmed, and a
  // clear × when it has a value and isn't required.
  //
  // A click on the field opens the calendar (DatePicker) under it and leaves the caret in the
  // field, so a date can still be typed: 2026/12/22, 2026-12-22 or 22.12.2026, with an optional
  // " 14:30", read on Enter or when the field is left (an unreadable entry goes back to the value).
  // ↓ or the icon opens it with focus on the calendar. With a time, a row under the calendar has
  // the hour and minute, Now and Done. min and max disable the days outside them, and a value
  // typed outside them is flagged the way the native field did (the form's validity).
  //
  // `id`, aria-*, `required`, `disabled`, `tabindex` and other attributes go to the text field, so
  // a <label for> or a wrapping <label> names it; `class` goes on the field's box. `oninput` and
  // `onchange` run when the value changes.
  //
  //   <DateInput type="datetime-local" class="ui-input" bind:value={starts} min={nowLocal} />
  import { tick } from 'svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';
  import DatePicker from './DatePicker.svelte';
  import Icon from './Icon.svelte';
  import Popover from './Popover.svelte';
  import { clampValue, compose, dayAllowed, formatValue, localDay, localTime, parseTyped, rangeMessage, splitValue, type DateKind } from './date-input';

  type Props = Omit<HTMLInputAttributes, 'type' | 'value' | 'min' | 'max' | 'class' | 'oninput' | 'onchange' | 'placeholder'> & {
    value?: string | null;
    type?: 'date' | 'datetime-local';
    min?: string | null;
    max?: string | null;
    class?: string;
    placeholder?: string;
    /** Runs when the value changes (picked, typed, cleared). */
    oninput?: () => void;
    onchange?: () => void;
  };
  let {
    value = $bindable(''),
    type = 'date',
    min = '',
    max = '',
    class: className = '',
    placeholder,
    required = false,
    disabled = false,
    oninput,
    onchange,
    ...rest
  }: Props = $props();

  const kind: DateKind = $derived(type === 'datetime-local' ? 'datetime' : 'date');
  const uid = $props.id();

  let open = $state(false);
  let field = $state<HTMLInputElement>();
  let picker = $state<ReturnType<typeof DatePicker>>();

  // What is typed, until it is read (null: the field shows the value).
  let draft = $state<string | null>(null);
  const shown = $derived(draft ?? formatValue(value, kind));
  const clearable = $derived(!required && !disabled && !!value);
  const invalid = $derived(rest['aria-invalid'] === true || rest['aria-invalid'] === 'true');

  // The time a day is picked with when there is no value yet (the time row can be set first).
  let spare = $state('00:00');
  const time = $derived(splitValue(value)?.time || spare);

  function set(next: string) {
    if (next === (value ?? '')) return;
    value = next;
    oninput?.();
    onchange?.();
  }

  // Outside min/max is flagged like the native field: the form's validity, which blocks a submit.
  $effect(() => {
    field?.setCustomValidity(draft === null ? rangeMessage(value ?? '', kind, min, max) : '');
  });

  /** Read what the field holds (on Enter, change and blur); unreadable text goes back to the value. */
  function commit() {
    draft = null;
    if (!field) return;
    const text = field.value;
    if (text !== formatValue(value, kind)) {
      const read = parseTyped(text, kind, time);
      if (read !== null) set(read);
    }
    field.value = formatValue(value, kind);
  }

  async function show(focusCalendar: boolean) {
    if (disabled) return;
    open = true;
    if (!focusCalendar) return;
    await tick();
    await picker?.focus();
  }
  async function hide() {
    open = false;
    await tick();
    field?.focus();
  }

  function pick(day: string) {
    if (kind === 'date') {
      set(day);
      void hide();
      return;
    }
    set(clampValue(compose(day, time, kind), kind, min, max));
  }

  function now() {
    const day = localDay();
    if (!dayAllowed(day, min, max) && kind === 'date') return;
    set(clampValue(compose(day, localTime(), kind), kind, min, max));
    if (kind === 'date') void hide();
  }

  function clear() {
    draft = null;
    set('');
    field?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && !open) {
      e.preventDefault();
      void show(true);
    } else if (e.key === 'ArrowDown' && open) {
      e.preventDefault();
      void picker?.focus();
    } else if (e.key === 'Enter') {
      commit();
    } else if (e.key === 'Escape') {
      if (draft !== null) {
        draft = null;
        e.preventDefault();
      }
      // An open calendar closes first (the Popover), not a dialog around the field.
      if (open) e.preventDefault();
    }
  }

  // The hour and minute fields: typed (two digits move on), ↑ ↓ step, read when left.
  let hDraft = $state<string | null>(null);
  let mDraft = $state<string | null>(null);
  let minuteEl = $state<HTMLInputElement>();
  const hh = $derived(hDraft ?? time.slice(0, 2));
  const mm = $derived(mDraft ?? time.slice(3, 5));

  function setTime(h: number, m: number) {
    const t = `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
    const day = splitValue(value)?.day;
    if (day) set(clampValue(compose(day, t, kind), kind, min, max));
    else spare = t;
  }
  function readPart(part: 'h' | 'm') {
    const text = part === 'h' ? hDraft : mDraft;
    if (part === 'h') hDraft = null;
    else mDraft = null;
    if (text === null || text === '') return;
    const n = Number(text);
    if (!Number.isInteger(n) || n < 0 || n > (part === 'h' ? 23 : 59)) return;
    if (part === 'h') setTime(n, +time.slice(3, 5));
    else setTime(+time.slice(0, 2), n);
  }
  function typePart(part: 'h' | 'm', e: Event & { currentTarget: HTMLInputElement }) {
    const digits = e.currentTarget.value.replace(/\D/g, '').slice(0, 2);
    e.currentTarget.value = digits;
    if (part === 'h') hDraft = digits;
    else mDraft = digits;
    if (digits.length === 2) {
      readPart(part);
      if (part === 'h') {
        minuteEl?.focus();
        minuteEl?.select();
      }
    }
  }
  function stepPart(part: 'h' | 'm', e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      readPart(part);
      return;
    }
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    const by = e.key === 'ArrowUp' ? 1 : -1;
    let h = +time.slice(0, 2);
    let m = +time.slice(3, 5);
    if (part === 'h') h = (h + by + 24) % 24;
    else m = (m + by + 60) % 60;
    if (part === 'h') hDraft = null;
    else mDraft = null;
    setTime(h, m);
  }

  // The panel can sit inside a <label> (the field's): a click on its plain parts must not reach the
  // label, which would hand it to the text field.
  function keepFromLabel(e: MouseEvent) {
    if (!(e.target as Element).closest('button, input, select, a, label')) e.preventDefault();
  }
  function panelKeys(e: KeyboardEvent) {
    if (e.key === 'Escape') e.preventDefault(); // the Popover closes; a dialog around it stays
  }

  /** The Popover's trigger props, split: the anchor (an attachment) for the field's row, aria for the text field. */
  function anchorOf(props: Record<string | symbol, unknown>) {
    const out: Record<symbol, unknown> = {};
    for (const k of Object.getOwnPropertySymbols(props)) out[k] = props[k];
    return out;
  }
  function ariaOf(props: Record<string | symbol, unknown>) {
    return { 'aria-expanded': props['aria-expanded'] as boolean, 'aria-controls': props['aria-controls'] as string | undefined };
  }
</script>

<span class="ui-input di {className}" class:invalid class:disabled class:open>
  <Popover label={kind === 'datetime' ? 'Choose date and time' : 'Choose date'} width="292px" focusOnOpen={false} bind:open>
    {#snippet trigger(props)}
      <!-- The row is the panel's anchor; focus sent back to it (Escape in the calendar) goes on to the text field. -->
      <span class="row" tabindex="-1" {...anchorOf(props)} onfocus={(e) => { if (e.target === e.currentTarget) field?.focus(); }}>
        <input
          {...rest}
          bind:this={field}
          class="txt"
          type="text"
          inputmode="numeric"
          autocomplete="off"
          spellcheck="false"
          aria-haspopup="dialog"
          {...ariaOf(props)}
          placeholder={placeholder ?? (kind === 'datetime' ? 'yyyy/mm/dd hh:mm' : 'yyyy/mm/dd')}
          value={shown}
          {required}
          {disabled}
          oninput={(e) => (draft = e.currentTarget.value)}
          onchange={commit}
          onblur={commit}
          onclick={() => { if (!open) void show(false); }}
          {onkeydown}
        />
        <button type="button" class="cal" tabindex="-1" aria-label={open ? 'Close calendar' : 'Open calendar'} {disabled} onclick={() => (open ? hide() : show(true))}>
          <Icon name="calendar" size={14} />
        </button>
        {#if clearable}
          <button type="button" class="clr" aria-label="Clear" tabindex={typeof rest.tabindex === 'number' && rest.tabindex < 0 ? -1 : undefined} onclick={clear}>
            <Icon name="x" size={14} />
          </button>
        {/if}
      </span>
    {/snippet}
    <div class="panel" role="presentation" onclick={keepFromLabel} onkeydown={panelKeys}>
      <DatePicker bind:this={picker} value={splitValue(value)?.day ?? ''} min={min ?? ''} max={max ?? ''} title={kind === 'datetime' ? 'Pick a date and time' : 'Pick a date'} onpick={pick} />
      {#if kind === 'datetime'}
        <div class="foot ui-row ui-compact">
          <span class="ui-label" id="{uid}-time">Time</span>
          <span class="hm" role="group" aria-labelledby="{uid}-time">
            <input class="ui-input part ui-num" inputmode="numeric" maxlength="2" aria-label="Hour" value={hh}
              oninput={(e) => typePart('h', e)} onblur={() => readPart('h')} onkeydown={(e) => stepPart('h', e)} onfocus={(e) => e.currentTarget.select()} />
            <span class="colon" aria-hidden="true">:</span>
            <input class="ui-input part ui-num" inputmode="numeric" maxlength="2" aria-label="Minute" value={mm} bind:this={minuteEl}
              oninput={(e) => typePart('m', e)} onblur={() => readPart('m')} onkeydown={(e) => stepPart('m', e)} onfocus={(e) => e.currentTarget.select()} />
          </span>
          <span class="gap"></span>
          <button type="button" class="ui-btn ghost small" onclick={now}>Now</button>
          <button type="button" class="ui-btn primary small" onclick={hide}>Done</button>
        </div>
      {:else}
        <div class="foot ui-row ui-compact">
          <span class="gap"></span>
          <button type="button" class="ui-btn ghost small" disabled={!dayAllowed(localDay(), min, max)} onclick={now}>Today</button>
        </div>
      {/if}
    </div>
  </Popover>
</span>

<style>
  /* The box is the caller's .ui-input (border, background, hover); the row inside fills it. */
  .di { display: inline-flex; align-items: stretch; height: var(--ctl-h); padding: 0; cursor: text; vertical-align: middle;
    font-variant-numeric: tabular-nums; }
  .di > :global(.pop-root) { display: flex; flex: 1 1 auto; min-width: 0; }
  .row { display: flex; align-items: center; flex: 1 1 auto; min-width: 0; outline: none; }
  .txt { flex: 1 1 auto; order: 1; min-width: 0; height: 100%; min-height: 0; margin: 0; padding: 0 10px 0 0; border: 0; background: none;
    color: inherit; font: inherit; font-variant-numeric: tabular-nums; outline: none; }
  .txt::placeholder { color: var(--dim); }
  .cal, .clr { display: grid; place-items: center; flex: none; align-self: stretch; padding: 0; border: 0; background: none; color: var(--muted);
    cursor: pointer; border-radius: var(--radius); }
  .cal { order: 0; width: 32px; padding-left: 2px; }
  .clr { order: 2; width: 28px; margin-right: 2px; color: var(--dim); }
  @media (hover: hover) { .cal:hover, .clr:hover { color: var(--text); } }
  .cal:focus-visible, .clr:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .di:has(.txt:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .di.invalid { border-color: var(--red); }
  .di.disabled { opacity: .5; cursor: not-allowed; }
  .di.disabled .cal { cursor: not-allowed; }

  /* The panel sits inside the field's box in the markup: it takes none of the caller's field type (a mono font, the text cursor). */
  .panel { display: grid; gap: 10px; padding: 4px; font: 400 var(--t-small)/1.4 var(--font-ui); letter-spacing: normal; text-transform: none;
    color: var(--text); cursor: default; }
  .foot { flex-wrap: nowrap; gap: 6px; padding-top: 10px; border-top: 1px solid var(--border); }
  .hm { display: inline-flex; align-items: center; gap: 2px; }
  .part { width: 40px; padding: 0 6px; text-align: center; font-size: var(--t-fine); }
  .colon { color: var(--muted); }
  .gap { flex: 1 1 auto; }
  .foot .ui-label { margin-right: 4px; }
</style>
