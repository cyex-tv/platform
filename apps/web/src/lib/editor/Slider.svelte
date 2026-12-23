<script lang="ts">
  // A setting as a slider with its number beside it: dragging shows the change as it goes
  // (`onlive`) and letting go lands it (`onset`); the number can be typed, ↑ ↓ step it by 1 and
  // Shift by 10. A typed number may pass the slider's end, up to `most`.
  type Props = {
    label: string;
    value: number;
    min?: number;
    max: number;
    most?: number;
    unit?: string;
    disabled?: boolean;
    onlive: (v: number) => void;
    onset: (v: number) => void;
  };
  let { label, value, min = 0, max, most = max, unit = 'px', disabled = false, onlive, onset }: Props = $props();
  let text = $state('');
  const shown = $derived(Math.round(value));
  $effect(() => {
    text = String(shown);
  });

  function set(v: number) {
    const n = Math.min(most, Math.max(min, Math.round(v)));
    text = String(n);
    if (n !== shown) onset(n);
  }
  function typed() {
    const v = Number(text.replace(',', '.'));
    if (!text.trim() || !Number.isFinite(v)) text = String(shown);
    else set(v);
  }
  function keydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      typed();
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      set((Number(text) || 0) + (e.shiftKey ? 10 : 1) * (e.key === 'ArrowUp' ? 1 : -1));
    } else if (e.key === 'Escape' && text !== String(shown)) {
      e.preventDefault();
      e.stopPropagation();
      text = String(shown);
    }
  }
</script>

<div class="sl">
  <span class="ui-label" aria-hidden="true">{label}</span>
  <input class="r" type="range" {min} max={Math.max(max, min + 1)} step="1" value={shown} {disabled} aria-label={label} aria-valuetext="{shown} {unit}"
    oninput={(e) => onlive(+e.currentTarget.value)} onchange={(e) => onset(+e.currentTarget.value)} />
  <span class="n"><input inputmode="numeric" bind:value={text} {disabled} aria-label="{label} in {unit}" onkeydown={keydown} onblur={typed} /><span aria-hidden="true">{unit}</span></span>
</div>

<style>
  .sl { display: grid; grid-template-columns: 76px minmax(0, 1fr) 58px; align-items: center; gap: 8px; min-height: 26px; }
  .r { width: 100%; margin: 0; accent-color: var(--primary); }
  .n { position: relative; display: flex; align-items: center; }
  .n input { width: 100%; min-width: 0; height: 26px; padding: 0 22px 0 4px; border: 1px solid var(--border-strong); border-radius: var(--radius-btn); background: var(--bg); color: var(--text);
    font: inherit; font-size: var(--t-fine); font-variant-numeric: tabular-nums; text-align: right; }
  .n span { position: absolute; right: 6px; font-size: 11px; color: var(--dim); pointer-events: none; }
  input:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  :global(html[data-input='touch']) .sl { min-height: 40px; }
  :global(html[data-input='touch']) .r { height: 40px; }
  :global(html[data-input='touch']) .n input { height: 36px; font-size: 16px; }
</style>
