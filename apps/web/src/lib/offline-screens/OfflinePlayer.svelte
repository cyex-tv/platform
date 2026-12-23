<script lang="ts">
  // An offline screen as a viewer sees it (ADR 0093), filling its 16:9 parent: shown whole with bars, looping
  // without sound. A flashing one, and everything under reduced motion, is the still with a play button.
  // It takes the smallest file that covers the box, and leaves the still in place when a file won't play.
  import Icon from '$lib/components/Icon.svelte';
  import { reducedMotion } from '$lib/media.svelte';
  import { fileFor } from './check';

  type Props = {
    screen: { id: string; animated: boolean; flashing: boolean; posterUrl?: string | null; files: readonly { height: number; url: string }[] };
    /** Whose it is, for the accessible name. */
    label?: string;
  };
  let { screen, label = 'Offline screen' }: Props = $props();

  let box = $state<HTMLElement>();
  let video = $state<HTMLVideoElement>();
  /** What the play button last said; null until it is pressed. */
  let asked = $state<boolean | null>(null);
  let broken = $state(false);
  let shows = $state(false);
  $effect(() => {
    void screen.id;
    asked = null;
    broken = false;
    shows = false;
  });
  const moves = $derived(screen.animated && screen.files.length > 0 && !broken);
  const playing = $derived(moves && (asked ?? (!screen.flashing && !reducedMotion.matches)));
  // The file is loaded once it is first to play, then kept, so Pause holds the picture it stopped at.
  let loaded = $state<string | null>(null);
  $effect(() => {
    if (!playing || !box) return;
    loaded = fileFor(screen.files, box.clientHeight * devicePixelRatio)?.url ?? null;
  });
  const src = $derived(loaded && screen.files.some((f) => f.url === loaded) ? loaded : null);
  $effect(() => {
    if (!video || !src) return;
    if (playing) void video.play()?.catch(() => {});
    else video.pause();
  });
</script>

<div class="player" bind:this={box}>
  {#if screen.posterUrl}<img src={screen.posterUrl} alt={label} decoding="async" />{/if}
  {#if moves && src}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={video} class:shows {src} loop muted playsinline preload="auto" aria-hidden="true" onplaying={() => (shows = true)} onerror={() => (broken = true)}></video>
  {/if}
  {#if moves}
    <button class="toggle" class:big={!playing && !shows} type="button" aria-label={playing ? 'Pause' : 'Play'} title={playing ? 'Pause' : 'Play'} onclick={() => (asked = !playing)}>
      <Icon name={playing ? 'pause' : 'play'} size={!playing && !shows ? 22 : 16} />
    </button>
  {/if}
</div>

<style>
  .player { position: absolute; inset: 0; }
  img, video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  video { opacity: 0; }
  video.shows { opacity: 1; }
  .toggle { position: absolute; left: 8px; bottom: 8px; display: grid; place-items: center; width: 36px; height: 36px; padding: 0; border: 1px solid var(--border-strong);
    border-radius: var(--radius); background: var(--elevated); color: var(--text); cursor: pointer; }
  .toggle.big { left: 50%; bottom: auto; top: 50%; width: 56px; height: 56px; translate: -50% -50%; }
  @media (hover: hover) { .toggle:hover { background: var(--elevated-2); } }
  .toggle:active { opacity: .6; }
  .toggle:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
</style>
