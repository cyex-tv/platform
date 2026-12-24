<script lang="ts">
  // Pick a colour by eye: a field (across: how strong, up: how bright) and a hue strip, with ready
  // swatches, the hex code and, where the browser has one, an eyedropper beside them. Always open and
  // always the same size, so nothing moves while picking. `value` is `#rrggbb`, or null for none;
  // `text` is the hex field as typed, so a half-typed code isn't lost.
  //   <ColorPicker label="Color" bind:text value={normalize(text)} presets={PRESETS} />
  import { untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { clamp, follow, hsvToHex, type Hsv } from './color';

  type Props = {
    label: string;
    /** The hex field as typed; '' for no colour. */
    text: string;
    /** `text` as `#rrggbb`, or null when it is empty or not a colour. */
    value: string | null;
    presets: readonly { name: string; hex: string }[];
    invalid?: boolean;
    describedby?: string;
  };
  let { label, text = $bindable(), value, presets, invalid = false, describedby }: Props = $props();

  // Where the handles are. Kept apart from the hex: a grey has no hue, black no saturation.
  let at = $state<Hsv>({ h: 217, s: 0.76, v: 0.96 });
  $effect.pre(() => {
    const hex = value;
    if (hex) at = follow(hex, untrack(() => at));
  });

  const set = (next: Partial<Hsv>) => {
    at = { ...at, ...next };
    text = hsvToHex(at);
  };

  let field: HTMLElement;
  function point(e: PointerEvent) {
    const r = field.getBoundingClientRect();
    set({ s: clamp((e.clientX - r.left) / r.width), v: 1 - clamp((e.clientY - r.top) / r.height) });
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    field.setPointerCapture(e.pointerId);
    point(e);
  }
  function keys(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.01;
    const move: Record<string, Partial<Hsv>> = {
      ArrowLeft: { s: clamp(at.s - step) },
      ArrowRight: { s: clamp(at.s + step) },
      ArrowUp: { v: clamp(at.v + step) },
      ArrowDown: { v: clamp(at.v - step) },
    };
    if (!move[e.key]) return;
    e.preventDefault();
    set(move[e.key]);
  }

  // Chrome and Edge can take a colour from anywhere on the screen; others don't get the button.
  type Dropper = new () => { open(): Promise<{ sRGBHex: string }> };
  const dropper = typeof window === 'undefined' ? undefined : (window as unknown as { EyeDropper?: Dropper }).EyeDropper;
  async function drop() {
    try {
      const { sRGBHex } = await new dropper!().open();
      text = sRGBHex.toLowerCase();
    } catch {
      /* closed without picking */
    }
  }
  const pct = (n: number) => `${Math.round(n * 100)}%`;
</script>

<div class="cp" role="group" aria-label={label}>
  <div class="mix">
    <!-- Two axes: arrow keys change both, the text says where it stands. -->
    <div class="field" bind:this={field} role="slider" tabindex="0" aria-label="Strength and brightness" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(at.s * 100)}
      aria-valuetext="Strength {pct(at.s)}, brightness {pct(at.v)}" style:--hue={hsvToHex({ h: at.h, s: 1, v: 1 })}
      onpointerdown={down} onpointermove={(e) => field.hasPointerCapture(e.pointerId) && point(e)} onkeydown={keys}>
      <i class="dot" class:off={!value} style:left={pct(at.s)} style:top={pct(1 - at.v)} style:background={value ?? 'transparent'}></i>
    </div>
    <input class="hue" type="range" min="0" max="359" step="1" aria-label="Hue" value={Math.round(at.h)} oninput={(e) => {
      const h = Number(e.currentTarget.value);
      // From a grey or black the strip would change nothing: start from a clear colour.
      set(at.s < 0.05 || at.v < 0.05 || !value ? { h, s: 0.76, v: 0.9 } : { h });
    }} />
  </div>
  <div class="side">
    <ul class="swatches" aria-label="Preset colors">
      {#each presets as c (c.hex)}
        <li><button class="swatch" type="button" style:background={c.hex} aria-label={c.name} aria-pressed={value === c.hex} title={c.name} onclick={() => (text = c.hex)}>{#if value === c.hex}<Icon name="check" size={14} />{/if}</button></li>
      {/each}
    </ul>
    <div class="code">
      <input class="ui-input ui-mono hex" bind:value={text} placeholder="#3b82f6" maxlength="7" spellcheck="false" autocomplete="off" aria-label="Hex color"
        aria-invalid={invalid ? 'true' : undefined} aria-describedby={describedby} />
      {#if dropper}<button class="ui-btn secondary pick" type="button" onclick={drop} aria-label="Pick a color from the screen" title="Pick a color from the screen"><Icon name="pipette" size={16} /></button>{/if}
      <button class="ui-btn secondary" type="button" disabled={!text} onclick={() => (text = '')}>Clear</button>
    </div>
  </div>
</div>

<style>
  .cp { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 16px; }
  .mix { display: grid; grid-template-rows: 116px auto; gap: 12px; min-width: 0; }
  .field { position: relative; border-radius: var(--radius); cursor: crosshair; touch-action: none; box-shadow: inset 0 0 0 1px var(--border);
    background: linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, transparent), var(--hue); }
  .field:focus-visible, .hue:focus-visible, .swatch:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .dot { position: absolute; width: 16px; height: 16px; margin: -8px 0 0 -8px; border-radius: 50%; border: 2px solid #fff; box-shadow: 0 0 0 1px rgb(0 0 0 / .6); pointer-events: none; }
  .dot.off { visibility: hidden; }
  .hue { -webkit-appearance: none; appearance: none; width: 100%; height: 14px; margin: 0; border-radius: var(--radius); cursor: pointer;
    background: linear-gradient(to right, #f00, #ff0 16.7%, #0f0 33.3%, #0ff 50%, #00f 66.7%, #f0f 83.3%, #f00); }
  .hue::-webkit-slider-thumb { -webkit-appearance: none; width: 10px; height: 20px; border: 2px solid #fff; border-radius: var(--radius); background: transparent; box-shadow: 0 0 0 1px rgb(0 0 0 / .6); }
  .hue::-moz-range-thumb { box-sizing: border-box; width: 10px; height: 20px; border: 2px solid #fff; border-radius: var(--radius); background: transparent; box-shadow: 0 0 0 1px rgb(0 0 0 / .6); }
  .side { display: grid; align-content: space-between; gap: 12px; }
  .swatches { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(8, 28px); gap: 6px; }
  .swatch { display: grid; place-items: center; width: 28px; height: 28px; padding: 0; border: 0; border-radius: var(--radius); color: #fff; cursor: pointer; box-shadow: inset 0 0 0 1px rgb(127 127 127 / .35); }
  .swatch :global(svg) { filter: drop-shadow(0 0 1.5px #000); }
  .code { display: flex; gap: 8px; }
  .hex { flex: 1; min-width: 90px; width: 90px; }
  .pick { width: 36px; padding: 0; }
  :global(html[data-input='touch']) .pick { width: 44px; }
  :global(html[data-input='touch']) .hue { height: 28px; }
  :global(html[data-input='touch']) .hue::-webkit-slider-thumb { height: 34px; width: 14px; }
  @media (max-width: 639.98px) {
    .cp { grid-template-columns: minmax(0, 1fr); }
    .swatches { grid-template-columns: repeat(8, minmax(0, 1fr)); }
    .swatch { width: 100%; height: 34px; }
  }
</style>
