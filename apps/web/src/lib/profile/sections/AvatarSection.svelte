<script lang="ts">
  // Settings → Profile picture (/me/settings/picture, owner only; ADR 0051). The picture you show, large
  // (with its still first frame beside it when it moves), Upload, and the switches: your Twitch or
  // Kick picture instead (the custom ones are kept), and the animated version or the still. Then
  // your last pictures to switch back to with one click, each with Delete. No editor: the server
  // crops a picture that isn't square to its centre. Custom pictures are for subscribers: without a
  // subscription the page says so and the history waits, greyed, for a resubscribe. Staff can stop
  // you uploading for a while or for good; the page says until when. The quick button on your
  // profile's picture shares this page's store, so an upload started there shows here too.
  import Avatar from '$lib/components/Avatar.svelte';
  import { limitsLine } from '$lib/components/avatar';
  import Icon from '$lib/components/Icon.svelte';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import { useToolButtons } from '$lib/components/btn';
  import { date } from '$lib/format';
  import Confirm from '$lib/tool/Confirm.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { ACCEPT, avatars, cancelUpload, effective, loadMine, pick, remove, setAnimated, upload, type Picture } from '../avatars.svelte';

  useToolButtons();

  let failedLoad = $state(false);
  $effect(() => {
    if (!avatars.mine && !avatars.loading && !failedLoad) loadMine().catch(() => (failedLoad = true));
  });

  const PLATFORM_NAME: Record<string, string> = { TWITCH: 'Twitch', KICK: 'Kick' };
  const mine = $derived(avatars.mine);
  const name = $derived(session.me?.identities[0]?.displayName ?? '');
  const platform = $derived(mine?.fallbackPlatform ? (PLATFORM_NAME[mine.fallbackPlatform] ?? 'connection') : 'connection');
  const current = $derived(mine?.pictures.find((p) => p.id === mine.currentId) ?? null);
  const shows = $derived(effective(mine));
  const custom = $derived(!!(mine?.subscribed && current?.state === 'READY'));
  const blockedLine = $derived(
    mine?.blocked ? (mine.blocked.until ? `You can't upload profile pictures until ${date(mine.blocked.until)}.` : "You can't upload profile pictures anymore.") : null,
  );
  const mayUpload = $derived(!!mine?.subscribed && !mine.blocked);
  const up = $derived(avatars.upload);
  const pct = $derived(up ? Math.round(up.share * 100) : 0);
  const anyReady = $derived(mine?.pictures.find((p) => p.state === 'READY') ?? null);

  let input = $state<HTMLInputElement>();
  let grid = $state<HTMLElement>();

  async function picked(ev: Event) {
    const el = ev.currentTarget as HTMLInputElement;
    const file = el.files?.[0];
    el.value = '';
    if (file) await upload(file);
  }

  /** The switch: on shows your connection's picture; off goes back to your newest ready picture. */
  function useConnection(on: boolean) {
    if (on) void pick(null);
    else if (anyReady) void pick(anyReady.id);
  }

  async function del(p: Picture) {
    if (await remove(p.id)) grid?.focus();
  }

  function stateLine(p: Picture): string {
    if (p.state === 'PROCESSING') return 'Processing';
    if (p.state === 'FAILED') return 'Failed';
    return date(p.createdAt);
  }
</script>

<PageHead title="Profile picture" line="The picture people see on cyex.tv and in the extension. Only you see this page.">
  {#snippet actions()}
    {#if mine && mayUpload}
      {#if up && !up.processing}
        <button class="ui-btn secondary send" type="button" onclick={cancelUpload}>Cancel upload</button>
      {:else}
        <button class="ui-btn primary send" type="button" disabled={!!up} onclick={() => input?.click()}><Icon name="upload" size={15} />Upload picture</button>
      {/if}
    {/if}
  {/snippet}
</PageHead>
<input bind:this={input} class="sr-only" type="file" accept={ACCEPT} tabindex="-1" aria-hidden="true" onchange={picked} />

{#if !mine}
  {#if failedLoad}
    <p class="note" role="alert">Couldn't load your pictures. <button class="ui-btn secondary small" type="button" onclick={() => { failedLoad = false; }}>Try again</button></p>
  {:else}
    <p class="loading" role="status">Loading your pictures…</p>
  {/if}
{:else}
  {#if !mine.subscribed}
    <p class="note" role="status" data-testid="avatar-subscribe">
      <Icon name="star" size={14} /><span>Custom profile pictures are for subscribers. Your pictures are kept and show again when you subscribe.</span>
      <a class="ui-btn primary" href="/me/subscription">Subscribe</a>
    </p>
  {:else if blockedLine}
    <p class="note" role="status" data-testid="avatar-blocked"><Icon name="lock" size={14} /><span>{blockedLine} You can still switch between your pictures below.</span></p>
  {/if}

  <div class="cq"><div class="cols">
    <div class="col">
      <Section title="Current picture">
        <div class="now">
          <figure class="big">
            <span class="frame">
              <Avatar src={shows} {name} size={128} eager />
              {#if up}
                <span class="busy" aria-hidden="true">
                  {#if up.processing}<span class="spin"></span><span class="what">Processing</span>{:else}<span class="pct ui-num">{pct}%</span><span class="bar" style:transform="scaleX({up.share})"></span>{/if}
                </span>
              {/if}
            </span>
            <figcaption>{custom && current?.animated ? 'Animated' : custom ? 'Your picture' : `Your ${platform} picture`}</figcaption>
          </figure>
          {#if custom && current?.animated}
            <figure class="big">
              <span class="frame"><img src={current.files.staticUrl} alt="" width="128" height="128" /></span>
              <figcaption>Still, for reduced motion</figcaption>
            </figure>
          {/if}
          <span class="sr-only" aria-live="polite">{up ? (up.processing ? 'Processing your new picture' : `Uploading, ${pct}%`) : ''}</span>
        </div>
        <p class="meta">
          {#if custom && current}
            Uploaded {date(current.createdAt)} · {current.width}×{current.height} px{current.width !== current.height ? ', cropped to the centre' : ''}
          {:else if mine.fallbackAvatar}
            Shown from your {platform} account. It updates when you change it there.
          {:else}
            Your {platform} account has no picture, so your initial shows.
          {/if}
        </p>
        {#if mayUpload}<p class="limits">{limitsLine(mine.limits)} Up to {mine.limits.uploadsPerHour} uploads an hour.</p>{/if}
      </Section>

      {#if mine.pictures.length}
      <Section title="Options">
        {#if mine.subscribed}
        <Row label="Use my {platform} picture" inline for="av-conn" hint="Your pictures stay below, ready to switch back to.">
          <input id="av-conn" class="ui-switch" type="checkbox" role="switch" checked={!mine.currentId}
            disabled={!mine.subscribed || avatars.busy !== null || (!mine.currentId && !anyReady)}
            onchange={(e) => useConnection(e.currentTarget.checked)} />
        </Row>
        {/if}
        <Row label="Show the animated version" inline for="av-anim"
          hint="Turn this off to show the first frame. People using reduced motion always see a still picture.">
          <input id="av-anim" class="ui-switch" type="checkbox" role="switch" checked={mine.animated}
            disabled={avatars.busy !== null} onchange={(e) => void setAnimated(e.currentTarget.checked)} />
        </Row>
      </Section>
      {/if}
    </div>

    <div class="col">
      <Section title="Recent pictures"
        lead={!mine.pictures.length ? undefined : mine.subscribed ? `Click a picture to use it again. Your last ${mine.limits.history} are kept.` : 'Kept for when you subscribe again.'}>
        {#if !mine.pictures.length}
          <div class="empty" data-testid="avatar-empty">
            <p>No pictures yet.{mayUpload ? ' Upload one and it shows everywhere at once.' : ''}</p>
            {#if mayUpload}<button class="ui-btn secondary" type="button" disabled={!!up} onclick={() => input?.click()}>Upload picture</button>{/if}
          </div>
        {:else}
          <ul class="grid" class:off={!mine.subscribed} bind:this={grid} tabindex="-1" aria-label="Recent pictures">
            {#each mine.pictures as p (p.id)}
              {@const on = p.id === mine.currentId}
              <li class="tile" class:on>
                <button class="pic" type="button" aria-pressed={on}
                  aria-label={on ? `Picture from ${date(p.createdAt)}, in use` : p.state === 'FAILED' ? `Picture from ${date(p.createdAt)}, ${p.error ?? "couldn't be processed"}` : `Use picture from ${date(p.createdAt)}`}
                  disabled={!mine.subscribed || p.state !== 'READY' || avatars.busy !== null}
                  title={p.state === 'FAILED' ? (p.error ?? "Couldn't process this picture.") : undefined}
                  onclick={() => !on && pick(p.id)}>
                  {#if p.state === 'READY'}
                    <Avatar src={mine.animated && p.files.animatedUrl ? p.files.animatedUrl : p.files.staticUrl} animated={mine.animated && p.animated} {name} size={64} />
                  {:else}
                    <span class="ph" class:bad={p.state === 'FAILED'}>{#if p.state === 'PROCESSING'}<span class="spin"></span>{:else}<Icon name="ban" size={18} />{/if}</span>
                  {/if}
                  {#if on}<span class="tick" aria-hidden="true"><Icon name="check" size={12} /></span>{/if}
                </button>
                <span class="foot">
                  <span class="when" class:bad={p.state === 'FAILED'} title={p.state === 'FAILED' ? (p.error ?? "Couldn't process this picture.") : undefined}>{on ? (mine.subscribed ? 'In use' : 'Chosen') : stateLine(p)}</span>
                  <Confirm small label="Delete" confirm={on ? `Click again: your ${platform} picture shows instead` : 'Click again to delete'} busy={avatars.busy !== null} onconfirm={() => del(p)}>
                    {#snippet trigger(props)}
                      <button class="ui-btn ghost small del" type="button" {...props} aria-label="Delete picture from {date(p.createdAt)}" title="Delete" disabled={avatars.busy !== null}><Icon name="trash" size={14} /></button>
                    {/snippet}
                  </Confirm>
                </span>
              </li>
            {/each}
          </ul>
        {/if}
      </Section>
    </div>
  </div></div>
{/if}

<style>
  /* Cancel takes the place of Upload at its width, so nothing beside it moves. */
  .send { justify-content: center; min-width: 160px; }
  .cq { container-type: inline-size; }
  .cols { display: grid; grid-template-columns: minmax(0, 1fr); }
  .col { min-width: 0; }
  .col + .col > :global(.sec:first-child) { border-top: 1px solid var(--border); }
  @container (min-width: 1000px) {
    .cols { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); column-gap: 0; }
    .col:first-child { padding-right: 24px; }
    .col + .col { padding-left: 24px; border-left: 1px solid var(--border); }
    .col + .col > :global(.sec:first-child) { border-top: 0; }
  }

  .note { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; margin: 0 0 8px; padding: 10px 12px; border: 1px solid var(--border-strong);
    border-radius: var(--radius); font-size: var(--t-small); font-weight: 500; color: var(--text); }
  .note span { flex: 1 1 16rem; }
  .note :global(.icon) { color: var(--muted); }
  .loading { margin: 16px 0; font-size: var(--t-small); color: var(--muted); }

  .now { display: flex; flex-wrap: wrap; gap: 20px; margin: 4px 0 0; }
  .big { display: grid; gap: 8px; justify-items: start; margin: 0; }
  .frame { position: relative; display: inline-grid; width: 128px; height: 128px; }
  .frame img { width: 128px; height: 128px; border-radius: var(--radius); border: 1px solid var(--border); object-fit: cover; background: var(--surface-2); }
  figcaption { font-size: var(--t-fine); color: var(--muted); }
  .meta { margin: 12px 0 4px; font-size: var(--t-small); color: var(--muted); text-wrap: pretty; }
  .busy { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 6px; border-radius: var(--radius); overflow: hidden;
    background: color-mix(in srgb, var(--bg) 62%, transparent); color: var(--text); }
  .pct { font-size: 16px; font-weight: 600; }
  .what { font-size: var(--t-fine); font-weight: 500; }
  .bar { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; background: var(--accent); transform-origin: left; transition: transform var(--fast) linear; }
  .spin { width: 18px; height: 18px; border: 2px solid var(--border-strong); border-top-color: var(--text); border-radius: 50%; animation: ui-spin .8s linear infinite; }
  .limits { margin: 12px 0 0; max-width: 72ch; font-size: var(--t-fine); line-height: 1.45; color: var(--muted); }

  .empty { display: grid; justify-items: start; gap: 10px; padding: 8px 0; }
  .empty p { margin: 0; font-size: var(--t-small); color: var(--muted); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(100px, 1fr)); gap: 16px 12px; margin: 8px 0 0; padding: 0; list-style: none; outline: none; }
  .grid.off { filter: grayscale(1); opacity: .55; }
  .tile { display: grid; justify-items: center; gap: 6px; min-width: 0; }
  .pic { position: relative; display: grid; place-items: center; width: 76px; height: 76px; padding: 0; border: 2px solid transparent; border-radius: calc(var(--radius) + 3px);
    background: none; cursor: pointer; transition: border-color var(--fast); }
  .pic:disabled { cursor: default; }
  .tile.on .pic { border-color: var(--primary); }
  @media (hover: hover) { .pic:not(:disabled):hover { border-color: var(--border-strong); } }
  .pic:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .ph { display: grid; place-items: center; width: 64px; height: 64px; border-radius: var(--radius); border: 1px dashed var(--border-strong); color: var(--muted); }
  .ph.bad { color: var(--red); border-color: color-mix(in srgb, var(--red) 50%, transparent); }
  .tick { position: absolute; right: -6px; top: -6px; display: grid; place-items: center; width: 20px; height: 20px; border-radius: var(--radius);
    background: var(--primary); color: var(--primary-ink); }
  .foot { display: flex; align-items: center; gap: 2px; max-width: 100%; }
  .when { font-size: var(--t-fine); color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .ui-btn.del { width: 32px; padding: 0; flex: none; }
  .when.bad { color: var(--red); }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } .bar { transition: none; } }
</style>
