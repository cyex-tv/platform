<script lang="ts">
  // A badge or paint picture: pick a file (or drop or paste one), check it against the API's
  // rules here, upload it (POST /v1/cosmetics/images), then read it back through GraphQL until its
  // files are made (cosmeticImage.ready). `imageId` is bound: set when the picture is ready,
  // cleared when a new one is picked. `busy` is bound too, so the form can wait for the picture
  // instead of refusing to save.
  import { onDestroy, onMount } from 'svelte';
  import { gql, uploadCosmeticImage } from '$lib/api';
  import type { CosmeticImageFieldsFragment } from '$lib/gql/graphql';
  import { COSMETIC_IMAGE } from '$lib/queries';
  import { safeUrl } from '$lib/cosmetics/paint';
  import { PICTURE_RULES, animationOf, checkAnimation, checkFile, checkSize, pictureAccept, pictureHint, waitReady, type PictureRules } from '$lib/cosmetics/upload';
  import { avifInfo, readBytes, typedPicture, untyped } from '$lib/picture-file';
  import { checkAvif } from '$lib/avif-support';
  import { loadPictureRules } from '$lib/cosmetics/limits';
  import { badgeOriginal, enlarge, pickBadgeFile } from '$lib/cosmetics/badgeFile';
  import { pickPaintFile } from '$lib/cosmetics/paintFile';
  import { avifSupported } from '$lib/avif-support';
  import { display } from '$lib/dpr.svelte';

  // A badge that has a picture shows its original at its real size (up to 512 px, smaller ones in a 72 px
  // box at least; a picture made before originals existed: the ladder file for 72 px), a paint's
  // in a 120 × 48 px box (cover), the file picked from its size ladder for the screen.
  const BADGE_PREVIEW = 72;
  const PAINT_PREVIEW = { height: 48, width: 120 } as const;

  type Props = {
    kind: 'badge' | 'paint';
    imageId?: string;
    busy?: boolean;
    current?: CosmeticImageFieldsFragment | null;
    label: string;
  };
  let { kind, imageId = $bindable(''), busy = $bindable(false), current = null, label }: Props = $props();

  // The API's own numbers (`limits`); the built-in copy until they arrive or if they can't.
  let rules = $state<PictureRules>(PICTURE_RULES);
  onMount(() => {
    void loadPictureRules().then((r) => (rules = r));
  });

  let phase = $state<'idle' | 'checking' | 'uploading' | 'making' | 'ready' | 'failed'>('idle');
  let problem = $state('');
  let image = $state<CosmeticImageFieldsFragment | null>(null);
  let local = $state<string | null>(null);
  let over = $state(false);
  // The made file wouldn't load (cdn.cyex.tv refused it or it's missing): the picture is saved,
  // but it shows nowhere, so say so instead of leaving an empty preview.
  let refused = $state<string | null>(null);
  let stop: AbortController | null = null;
  onDestroy(() => {
    stop?.abort();
    if (local) URL.revokeObjectURL(local);
  });

  $effect(() => {
    busy = phase === 'checking' || phase === 'uploading' || phase === 'making';
  });

  const shown = $derived(image ?? current);
  const avif = avifSupported();
  const madeName = $derived(
    !shown || !shown.ready
      ? null
      : kind === 'badge'
        ? (badgeOriginal(shown.files)?.name ?? pickBadgeFile(shown.files.map((f) => f.name), BADGE_PREVIEW, display.dpr)?.name ?? '4x.webp')
        : (pickPaintFile(shown, false, { ...PAINT_PREVIEW, dpr: display.dpr }, false, avif) ?? '1x.webp'),
  );
  const real = $derived(kind === 'badge' && shown?.ready ? badgeOriginal(shown.files) : null);
  // The preview's size is set when the dialog opens, from the badge it opens with: a pick, an
  // upload or a failure draws inside it, so nothing around it moves.
  const frame = $derived(kind === 'badge' && current?.ready ? badgeOriginal(current.files) : null);
  const remote = $derived(shown && madeName ? safeUrl(`${shown.host.replace(/\/+$/, '')}/${madeName}`) : null);
  // The picked file shows at once; the made file replaces it when it's ready (unless it won't load).
  const preview = $derived(remote && refused === remote ? local : phase === 'ready' ? (remote ?? local) : (local ?? remote));
  const cdnHost = $derived(remote ? new URL(remote).host : '');

  const failure = $derived(
    problem ||
      (remote && refused === remote
        ? `Processed, but ${cdnHost} refused to serve it. If every upload does, check whether the CDN firewall is blocking /cosmetics/.`
        : ''),
  );

  function setLocal(file: File | null) {
    if (local) URL.revokeObjectURL(local);
    local = file ? URL.createObjectURL(file) : null;
  }

  async function size(file: File): Promise<{ width: number; height: number } | null> {
    try {
      const bmp = await createImageBitmap(file);
      const out = { width: bmp.width, height: bmp.height };
      bmp.close();
      return out;
    } catch {
      return null;
    }
  }

  async function animation(file: File) {
    try {
      return animationOf(await readBytes(file));
    } catch {
      return null;
    }
  }

  async function use(file: File | undefined | null) {
    if (!file) return;
    stop?.abort();
    stop = new AbortController();
    const signal = stop.signal;
    imageId = '';
    image = null;
    problem = '';
    refused = null;
    // Reading the picture's size takes a moment; the form waits for it, and a newer pick wins.
    phase = 'checking';
    if (untyped(file)) file = await typedPicture(file);
    const bad = checkFile(file, kind, rules);
    const avif = file.type === 'image/avif';
    const decoded = bad ? null : await size(file);
    // A browser that decodes no AVIF leaves it to the server; one that does has found it broken.
    const blind = !bad && avif && !decoded && !(await checkAvif());
    // An AVIF's header says the size as the server checks it (crop and turn), so it wins.
    const dims = avif && (decoded || blind) ? (avifInfo(await readBytes(file)) ?? decoded) : decoded;
    const anim = !bad && dims ? await animation(file) : null;
    if (signal.aborted) return;
    const why =
      bad ??
      (dims
        ? (checkSize(kind, dims.width, dims.height, rules) ?? checkAnimation(kind, anim, dims.width, dims.height, rules))
        : blind
          ? null
          : 'This browser can’t read that file as a picture. Try another file.');
    if (why) {
      setLocal(null);
      phase = 'failed';
      problem = why;
      return;
    }
    setLocal(file);
    phase = 'uploading';
    try {
      const up = await uploadCosmeticImage(file, kind, signal);
      phase = 'making';
      const img = await waitReady(async () => (await gql(COSMETIC_IMAGE, { id: up.id })).cosmeticImage, { signal });
      if (signal.aborted) return;
      image = img;
      imageId = img.id;
      phase = 'ready';
    } catch (err) {
      if (signal.aborted) return;
      phase = 'failed';
      problem = err instanceof Error ? err.message : 'Couldn’t upload picture. Try again.';
    }
  }

  function picked(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0];
    // Cleared, so picking the same file again (after a failure, say) is a change too.
    e.currentTarget.value = '';
    void use(file);
  }

  function dropped(e: DragEvent) {
    e.preventDefault();
    over = false;
    void use(e.dataTransfer?.files?.[0]);
  }

  function pasted(e: ClipboardEvent) {
    const file = [...(e.clipboardData?.files ?? [])].find((f) => f.type.startsWith('image/') || untyped(f));
    if (!file) return;
    e.preventDefault();
    void use(file);
  }
</script>

<div class="ui-field">
  <span class="ui-label">{label}</span>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="pick"
    class:over
    ondragover={(e) => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); over = true; } }}
    ondragleave={() => (over = false)}
    ondrop={dropped}
    onpaste={pasted}
  >
    <span class="prev {kind}" class:real={!!frame} style:width={frame ? `${frame.width}px` : undefined} aria-hidden="true">
      {#if preview}<img src={preview} alt="" width={real && preview === remote ? real.width : undefined} height={real && preview === remote ? real.height : undefined} style:image-rendering={real && preview === remote ? enlarge(Math.max(real.width, real.height)) : undefined} onerror={() => { if (preview === remote) refused = remote; }} />{/if}
      {#if phase === 'uploading' || phase === 'making'}<span class="ui-spinner"></span>{/if}
    </span>
    <label class="ui-btn secondary">
      {shown || local ? 'Replace picture' : 'Choose picture'}
      <input class="file" type="file" accept={pictureAccept(kind)} onchange={picked} />
    </label>
    <!-- The hint, unseen, holds the room for every state and error said over it. -->
    <span class="say">
      <span class="ui-hint room" aria-hidden="true">{pictureHint(kind, rules)} Or drop it here.</span>
      <span class="ui-hint" class:gone={!!failure} role="status">
        {#if phase === 'checking'}Checking the file…{:else if phase === 'uploading'}Uploading…{:else if phase === 'making'}Making the files…{:else if phase === 'ready'}Ready.{:else}{pictureHint(kind, rules)} Or drop it here.{/if}
      </span>
      {#if failure}<span class="ui-error" role="alert">{failure}</span>{/if}
    </span>
  </div>
</div>

<style>
  .pick { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; border-radius: var(--radius); outline: 1px dashed transparent; outline-offset: 6px; }
  .pick.over { outline-color: var(--accent); }
  .prev { position: relative; display: grid; place-items: center; flex: none; height: 48px; border-radius: var(--radius); background: var(--elevated-2); overflow: hidden; }
  .prev > * { grid-area: 1 / 1; }
  .prev.badge { width: 72px; height: 72px; }
  .prev.badge img { width: 72px; height: 72px; }
  /* The original at its real pixel size, up to 512 px, never wider than the field. */
  .prev.badge.real { min-width: 72px; max-width: 100%; height: auto; min-height: 72px; aspect-ratio: 1; }
  .prev.badge.real img { width: auto; height: auto; max-width: 100%; max-height: 100%; }
  .prev.paint { width: 120px; }
  .prev img { max-width: 100%; max-height: 100%; object-fit: contain; }
  .prev.paint img { width: 100%; height: 100%; object-fit: cover; }
  label.ui-btn { position: relative; justify-content: center; min-width: 136px; cursor: pointer; }
  .say { display: grid; flex: 1 0 100%; align-items: start; min-height: 3lh; }
  .say > * { grid-area: 1 / 1; }
  .room, .gone { visibility: hidden; }
  .file { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
  label.ui-btn:has(.file:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
</style>
