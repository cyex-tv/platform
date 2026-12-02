<script lang="ts">
  // A rejection or a denial, with an optional reason: pick a ready reason (a click, or its number
  // key 1-9 while the text field isn't focused), type one, or neither and send it as it is. The
  // button says which: "Reject" with a reason, "Reject without reason" without one. The reason
  // goes to the uploader. Ctrl/Cmd+Enter sends from the field.
  //   <ReasonPicker bind:this={rp} title="Reject pupHmm" action="Reject" presets={reasons} onsubmit={(r) => …} />
  //   rp.open()      onsubmit gets the trimmed reason, '' for none
  import Dialog from '$lib/components/Dialog.svelte';

  type Props = {
    title: string;
    /** The verb on the button: "Reject", "Deny". */
    action: string;
    hint?: string;
    presets?: string[];
    max?: number;
    onsubmit: (reason: string) => Promise<void> | void;
  };
  let { title, action, hint = 'Optional. Shown to the uploader.', presets = [], max = 500, onsubmit }: Props = $props();

  let dialog: Dialog;
  let field = $state<HTMLTextAreaElement>();
  let reason = $state('');
  let busy = $state(false);
  const id = $props.id();
  const given = $derived(reason.trim());

  export function open() {
    reason = '';
    busy = false;
    dialog.open();
  }
  export function close() {
    dialog.close();
  }

  async function submit(ev?: SubmitEvent) {
    ev?.preventDefault();
    if (busy) return;
    busy = true;
    try {
      await onsubmit(given);
      dialog.close();
    } catch {
      // The page says why; the dialog stays open to try again.
    } finally {
      busy = false;
    }
  }
  function toggle(p: string) {
    reason = given === p ? '' : p;
  }
  function onkeydown(ev: KeyboardEvent) {
    if (ev.key === 'Enter' && (ev.ctrlKey || ev.metaKey)) {
      ev.preventDefault();
      void submit();
      return;
    }
    const inField = (ev.target as HTMLElement | null)?.closest('textarea, input');
    if (inField || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const n = Number(ev.key);
    if (Number.isInteger(n) && n >= 1 && n <= Math.min(9, presets.length)) {
      ev.preventDefault();
      toggle(presets[n - 1]);
    }
  }
</script>

<Dialog bind:this={dialog} {title} {busy} guard={!!given} onsubmit={submit} class="reason-picker">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rp" {onkeydown}>
    {#if presets.length}
      <div class="presets" role="group" aria-label="Ready reasons">
        {#each presets as p, i (p)}
          <button class="chip" type="button" aria-pressed={given === p} onclick={() => toggle(p)}>
            {#if i < 9}<span class="n" aria-hidden="true">{i + 1}</span>{/if}<span class="t">{p}</span>
          </button>
        {/each}
      </div>
    {/if}
    <label class="ui-field">
      <span class="ui-label">Reason <span class="opt">(optional)</span></span>
      <textarea class="ui-input" rows="3" maxlength={max} bind:value={reason} bind:this={field} aria-describedby="{id}-hint" placeholder="Write a reason or leave empty"></textarea>
      <span class="ui-hint" id="{id}-hint">{hint}</span>
    </label>
  </div>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn danger" type="submit" disabled={busy}>{busy ? 'Sending…' : given ? action : `${action} without reason`}</button>
  {/snippet}
</Dialog>

<style>
  .rp { display: grid; gap: 12px; }
  .presets { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { display: inline-flex; align-items: center; gap: 6px; min-height: var(--ctl-s); max-width: 100%; padding: 2px 10px 2px 6px; border: 1px solid var(--border-strong);
    border-radius: var(--radius); background: var(--surface); color: var(--muted); font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer;
    transition: border-color var(--fast), color var(--fast), background-color var(--fast); }
  .chip .n { display: inline-grid; place-items: center; min-width: 18px; height: 18px; border-radius: var(--radius-sm); background: var(--neutral-chip);
    font-family: var(--font-mono); font-size: 11px; color: var(--dim); }
  .chip .t { min-width: 0; overflow-wrap: anywhere; }
  .chip[aria-pressed='true'] { border-color: var(--accent-border); color: var(--text); font-weight: 600; }
  .chip[aria-pressed='true'] .n { background: var(--accent-dim); color: var(--accent-text); }
  .chip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .chip:active { opacity: .6; transition: none; }
  @media (hover: hover) { .chip:hover { color: var(--text); } }
  @media (hover: none) and (pointer: coarse) { .chip { min-height: 40px; } .chip .n { display: none; } }
  .opt { font-weight: 400; text-transform: none; letter-spacing: 0; color: var(--dim); }
  textarea { resize: vertical; min-height: 72px; }
</style>
