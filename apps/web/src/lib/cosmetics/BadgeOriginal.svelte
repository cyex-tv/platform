<script lang="ts">
  // A badge picture at its real pixel size, up to 512 px (a bigger upload was scaled down to
  // 512): the `original` file, not a ladder size. Small pixel art stays crisp where a dense
  // screen or a zoom enlarges it, a bigger picture scales smoothly. A picture made before
  // originals existed shows its largest ladder size instead (never enlarged past its own size).
  // An animated badge draws its first frame at once and moves once its animation has loaded and
  // while it is on screen; under reduced motion it stays on the first frame (see ./anim.svelte).
  import type { Badge } from './store.svelte';
  import { reduced } from './reduced.svelte';
  import { safeUrl } from './paint';
  import { badgeFiles, badgeOriginal, enlarge, pickSized } from './badgeFile';
  import { playback } from './anim.svelte';

  type Props = { badge: Pick<Badge, 'name' | 'tooltip' | 'image'> };
  let { badge }: Props = $props();

  const animated = $derived(badge.image.animated);
  const fileFor = (still: boolean) => {
    const { sized, moving } = badge.image;
    if (sized) {
      // The largest there is, by its address.
      const all = still || !moving?.length ? sized : moving;
      const side = Math.max(0, ...all.map((p) => p.size));
      const name = pickSized(all, side, 1);
      return name ? { name, width: side, height: side } : null;
    }
    const files = badge.image.files;
    const original = badgeOriginal(files, still);
    if (original) return original;
    // Before originals: the largest ladder size there is.
    const last = badgeFiles(files.map((f) => f.name), still).at(-1);
    const entry = files.find((f) => f.name === last?.name);
    return last ? { name: last.name, width: entry?.width || last.px, height: entry?.height || last.px } : null;
  };
  const file = $derived(fileFor(animated));
  const address = (name: string | undefined) => (name ? safeUrl(badge.image.sized ? name : `${badge.image.host.replace(/\/+$/, '')}/${name}`) : null);
  const still = $derived(address(file?.name));
  const moving = $derived.by(() => {
    if (!animated || reduced.on) return null;
    const name = fileFor(false)?.name;
    return name !== file?.name ? address(name) : null;
  });
  let pic = $state<HTMLImageElement>();
  const play = playback(() => pic, () => moving);
  const src = $derived(still && (play.url ?? still));
  const side = $derived(file ? Math.max(file.width, file.height) : 0);
</script>

{#if file && src}
  <img bind:this={pic} class="orig" src={src} width={file.width} height={file.height} style:image-rendering={enlarge(side)} alt="" title={badge.tooltip || badge.name} decoding="async" data-original={file.name} />
{/if}

<style>
  /* Real pixels, never larger than the column (a narrow phone shrinks it, smoothly). */
  .orig { display: block; max-width: 100%; height: auto; border-radius: var(--radius-sm); }
</style>
