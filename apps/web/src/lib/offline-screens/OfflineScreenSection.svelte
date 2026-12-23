<script lang="ts">
  // Settings → Profile picture → Offline screen (ADR 0093): the clip viewers with our extension or cyex deck
  // see on your channel page while you're offline. The preview is the size of a player in every state (nothing
  // set, uploading, checking, converting, failed, in use) with one line of words and one button under it, the
  // history has its three places from the start, and the switches never go away, so nothing on the page moves.
  // Hidden altogether until the API says the feature is on.
  import { setContext } from 'svelte';
  import { ApiError } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import { bytes, date } from '$lib/format';
  import Confirm from '$lib/tool/Confirm.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { ACCEPT, factsLine, failureText, limitsLine } from './check';
  import OfflinePlayer from './OfflinePlayer.svelte';
  import { cancel, finished, follow, loadOffline, offline, removeScreen, send, setPlatforms, useScreen, working, type Screen } from './store.svelte';

  // The page's h1 is the profile picture's: this one is an h2 of the same look.
  setContext('heading-level', 2);

  // Asked again on every visit: an upload may have finished meanwhile. Without an answer the section
  // stays away (an API that doesn't know offline screens says no the same way); only a lost connection is tried again.
  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let over = false;
    const ask = (wait: number) =>
      void loadOffline().catch((err) => {
        if (!over && err instanceof ApiError && ['offline', 'timeout'].includes(err.code)) timer = setTimeout(() => ask(Math.min(wait * 2, 60_000)), wait);
      });
    ask(5_000);
    return () => {
      over = true;
      clearTimeout(timer);
    };
  });

  const mine = $derived(offline.mine);
  const sending = $derived(offline.sending);
  const job = $derived(sending ? null : working(mine));
  const jobId = $derived(job?.id ?? null);
  $effect(() => {
    if (jobId) return follow();
  });

  const current = $derived(mine?.current ?? null);
  // Only finished ones are in the history here: one in progress, or the last that failed, is in the preview.
  const kept = $derived(mine?.limits.history ?? 3);
  const ready = $derived(finished(mine, kept));
  /** The places of the history, empty ones included. */
  const places = $derived<(Screen | null)[]>([...ready, ...Array(Math.max(0, kept - ready.length)).fill(null)]);
  const mayUpload = $derived(!!mine?.subscribed && !mine.blocked);
  /** A failure from here, or the server's from while you were away. It stays until it is dismissed or something else is uploaded. */
  const problem = $derived.by(() => {
    if (sending || job || !mayUpload) return null;
    if (offline.problem) return offline.problem;
    const failed = mine?.history.find((s) => s.state === 'FAILED');
    return failed ? { text: failureText(failed), retry: null, id: failed.id } : null;
  });

  const spent = $derived(!!mine && mine.uploadsLeft < 1);
  const free = $derived(mayUpload && !spent && !sending && !job);
  const pct = $derived(sending ? Math.floor(sending.share * 100) : (job?.progress ?? 0));
  const share = $derived(sending ? sending.share : job?.state === 'CONVERTING' ? job.progress / 100 : 0);

  type View = { big: string; spin?: boolean; title: string; text: string };
  const view = $derived.by<View | null>(() => {
    if (sending?.step === 'reading') return { big: 'Reading', spin: true, title: 'Reading the file', text: 'Its length and size are checked before it is sent.' };
    if (sending?.step === 'finishing') return { big: 'Finishing', spin: true, title: 'Finishing the upload', text: 'Keep this tab open.' };
    if (sending) return { big: `${pct}%`, title: 'Uploading', text: `${bytes(Math.round(sending.share * sending.bytes))} of ${bytes(sending.bytes)}. Keep this tab open.` };
    if (job?.state === 'UPLOADING') return { big: 'Waiting', title: 'Waiting for an upload', text: 'It is running in another tab, or it was interrupted. Cancel it to start a new one.' };
    if (job?.state === 'CHECKING') return { big: 'Checking', spin: true, title: 'Checking the file', text: 'You can leave this page. It carries on without you.' };
    if (job) return { big: `${pct}%`, title: 'Converting', text: 'You can leave this page. It shows as soon as it is ready.' };
    return null;
  });
  const line = $derived.by<{ title: string; text: string }>(() => {
    if (view) return view;
    if (problem) return { title: 'That didn’t work', text: problem.text };
    if (current) {
      const facts = `${factsLine(current)} · uploaded ${date(current.createdAt)}`;
      if (!mine?.subscribed) return { title: 'Not shown now', text: facts };
      return { title: 'In use', text: current.flashing ? `${facts}. It flashes, so viewers get a still and a play button.` : facts };
    }
    if (ready.length) return { title: 'Switched off', text: 'Viewers see the usual offline page. Your screens are kept.' };
    return { title: 'Nothing set', text: 'Viewers see the usual offline page.' };
  });
  const blockedLine = $derived(mine?.blocked ? (mine.blocked.until ? `You can’t upload offline screens until ${date(mine.blocked.until)}.` : 'You can’t upload offline screens anymore.') : null);
  const left = $derived(
    !mine ? '' : spent ? `You’ve used your ${mine.limits.uploadsPerDay} uploads in 24 hours. Try again later.` : `${mine.uploadsLeft} of ${mine.limits.uploadsPerDay} uploads left in 24 hours.`,
  );

  let input = $state<HTMLInputElement>();
  let list = $state<HTMLElement>();
  let over = $state(false);
  const choose = () => input?.click();

  function picked(ev: Event) {
    const el = ev.currentTarget as HTMLInputElement;
    const file = el.files?.[0];
    el.value = '';
    if (file) void send(file);
  }
  const carriesFile = (e: DragEvent) => !!e.dataTransfer?.types.includes('Files');
  // A file dropped on the preview never opens in the tab, also while nothing can be uploaded.
  function ondragover(e: DragEvent) {
    if (!carriesFile(e)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = free ? 'copy' : 'none';
    over = free;
  }
  function ondragleave(e: DragEvent) {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) over = false;
  }
  function ondrop(e: DragEvent) {
    if (!carriesFile(e)) return;
    e.preventDefault();
    over = false;
    const file = e.dataTransfer?.files[0];
    if (file && free) void send(file);
  }

  async function dismiss() {
    const p = problem;
    offline.problem = null;
    if (p?.id) await removeScreen(p.id);
  }
  const showScreen = (on: boolean) => useScreen(on ? (ready[0]?.id ?? null) : null);
  /** Saves a switch, and puts it back when that failed. */
  async function flip(el: HTMLInputElement, save: (on: boolean) => Promise<boolean>) {
    const on = el.checked;
    if (!(await save(on))) el.checked = !on;
  }
  async function del(s: Screen) {
    if (await removeScreen(s.id)) list?.focus();
  }

  const caption = (s: Screen, on: boolean): string => (on ? (mine?.subscribed ? 'In use' : 'Chosen') : date(s.createdAt));
</script>

{#if mine?.enabled}
  <div class="offline" data-testid="offline-screen">
    <PageHead title="Offline screen" line="A short looping clip for your channel page. Viewers with our extension or cyex deck see it while you’re offline." />
    <input bind:this={input} class="sr-only" type="file" accept={ACCEPT} tabindex="-1" aria-hidden="true" onchange={picked} />

    {#if !mine.subscribed}
      <p class="note" role="status" data-testid="offline-subscribe">
        <Icon name="star" size={14} /><span>Offline screens are for subscribers.{ready.length ? ' Yours are kept and show again when you subscribe.' : ''}</span>
        <a class="ui-btn primary" href="/me/subscription">Subscribe</a>
      </p>
    {:else if blockedLine}
      <p class="note" role="status" data-testid="offline-blocked"><Icon name="lock" size={14} /><span>{blockedLine}{ready.length ? ' You can still switch between your screens.' : ''}</span></p>
    {/if}

    <div class="cq"><div class="cols">
      <div class="col">
        <Section title="Preview" level={3}>
          <!-- The preview is a player: dark in both themes, with its own words and buttons on it. -->
          <div class="stage" class:over data-theme="dark" role="group" aria-label="Preview" {ondragover} {ondragleave} {ondrop}>
            {#if sending?.video}
              <!-- svelte-ignore a11y_media_has_caption -->
              <video class="under" src={sending.url} muted playsinline preload="metadata" aria-hidden="true"></video>
            {:else if sending}
              <img class="under" src={sending.url} alt="" />
            {:else if !view && !problem && current}
              <OfflinePlayer screen={current} label="Your offline screen" />
            {/if}
            {#if view}
              <div class="cover" aria-hidden="true">
                {#if view.spin}<span class="spin"></span>{/if}
                <span class="bigword">{view.big}</span>
                <span class="track"><span class="fill" style:transform="scaleX({share})"></span></span>
              </div>
            {:else if problem}
              <div class="cover plain" aria-hidden="true"><Icon name="ban" size={28} /></div>
              <button class="dismiss" type="button" aria-label="Dismiss" title="Dismiss" disabled={offline.busy !== null} onclick={dismiss}><Icon name="x" size={16} /></button>
            {:else if !current}
              {#if free}
                <!-- The button under the preview does the same for the keyboard. -->
                <button class="cover plain drop" type="button" tabindex="-1" onclick={choose}><Icon name="upload" size={28} /><span>Drop a video, GIF or picture here</span></button>
              {:else}
                <div class="cover plain" aria-hidden="true"><Icon name="tv" size={28} /></div>
              {/if}
            {/if}
            {#if over}<div class="cover target" aria-hidden="true"><span>Drop it to upload</span></div>{/if}
          </div>

          <div class="under-stage">
            <p class="line" class:bad={!view && !!problem} role={!view && problem ? 'alert' : undefined}><strong>{line.title}</strong><span>{line.text}</span></p>
            {#if mayUpload}
              <div class="acts">
                {#if view}
                  <button class="ui-btn secondary" type="button" disabled={offline.busy !== null} onclick={cancel}>Cancel</button>
                {:else}
                  {#if problem?.retry}
                    <button class="ui-btn primary" type="button" disabled={!free} onclick={() => problem.retry && send(problem.retry)}>Try again</button>
                  {:else}
                    <button class="ui-btn primary" type="button" disabled={!free} onclick={choose}>Choose a file</button>
                  {/if}
                {/if}
              </div>
            {/if}
          </div>
          <span class="sr-only" aria-live="polite">{view ? view.title : ''}</span>
          {#if mayUpload}<p class="limits">{limitsLine(mine.limits)} <span class:spent>{left}</span></p>{/if}
        </Section>
      </div>

      <div class="col">
        <Section title="Recent offline screens" level={3} lead={mine.subscribed ? `Click one to use it again. Your last ${mine.limits.history} are kept.` : 'Kept for when you subscribe.'}>
          <ul class="tiles" class:off={!mine.subscribed} bind:this={list} tabindex="-1" aria-label="Recent offline screens">
            {#each places as s, i (s?.id ?? `empty-${i}`)}
              {#if s}
                {@const on = s.id === current?.id}
                <li class="tile" class:on>
                  <button class="pic" type="button" data-theme="dark" aria-pressed={on} aria-label={on ? `Offline screen from ${date(s.createdAt)}, in use` : `Use offline screen from ${date(s.createdAt)}`}
                    disabled={!mine.subscribed || offline.busy !== null} onclick={() => !on && useScreen(s.id)}>
                    {#if s.posterUrl}<img src={s.posterUrl} alt="" loading="lazy" decoding="async" />{:else}<Icon name="tv" size={18} />{/if}
                  </button>
                  <span class="foot">
                    <span class="when">{#if on}<Icon name="check" size={13} />{/if}{caption(s, on)}</span>
                    <Confirm small label="Delete" confirm={on ? 'Click again: viewers then see the usual page' : 'Click again to delete'} busy={offline.busy !== null} onconfirm={() => del(s)}>
                      {#snippet trigger(props)}
                        <button class="ui-btn ghost small del" type="button" {...props} aria-label="Delete offline screen from {date(s.createdAt)}" title="Delete" disabled={offline.busy !== null}><Icon name="trash" size={14} /></button>
                      {/snippet}
                    </Confirm>
                  </span>
                </li>
              {:else}
                <li class="tile" aria-hidden="true"><span class="pic none"></span><span class="foot"><span class="when">Empty</span></span></li>
              {/if}
            {/each}
          </ul>
        </Section>

        <Section title="Where it shows" level={3}>
          <Row label="Show my offline screen" inline for="os-on" hint="Off shows none. Your screens are kept.">
            <input id="os-on" class="ui-switch" type="checkbox" role="switch" checked={!!current} disabled={!mine.subscribed || offline.busy !== null || (!current && !ready.length)}
              onchange={(e) => flip(e.currentTarget, showScreen)} />
          </Row>
          <Row label="On Twitch" icon="twitch" inline for="os-twitch">
            <!-- Twitch draws the screen's place only where its own offline picture is set. Always said: we can't see whether it is. -->
            {#snippet hint()}Needs an offline picture set on your Twitch channel (video player banner). <a class="ext" href="https://dashboard.twitch.tv/settings/channel" target="_blank" rel="noopener noreferrer">Twitch settings<span class="sr-only"> (opens in a new tab)</span></a>{/snippet}
            <input id="os-twitch" class="ui-switch" type="checkbox" role="switch" checked={mine.twitch} disabled={offline.busy !== null} onchange={(e) => flip(e.currentTarget, (on) => setPlatforms({ twitch: on }))} />
          </Row>
          <Row label="On Kick" icon="kick" inline for="os-kick" hint="Not shown on Kick yet, coming later. Your choice is kept.">
            <input id="os-kick" class="ui-switch" type="checkbox" role="switch" checked={mine.kick} disabled={offline.busy !== null} onchange={(e) => flip(e.currentTarget, (on) => setPlatforms({ kick: on }))} />
          </Row>
        </Section>
      </div>
    </div></div>
  </div>
{/if}

<style>
  .offline { margin-top: 28px; padding-top: 28px; border-top: 1px solid var(--border); }
  .offline :global(.head) { margin-bottom: 16px; }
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

  .stage { position: relative; width: 100%; max-width: 720px; aspect-ratio: 16 / 9; margin-top: 8px; border: 1px solid var(--border-strong); border-radius: var(--radius-card); overflow: hidden;
    background: var(--bg); color: var(--text); }
  .under { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .cover { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 10px; width: 100%; padding: 16px; border: 0;
    background: color-mix(in srgb, var(--bg) 70%, transparent); color: var(--text); font: inherit; font-size: var(--t-small); text-align: center; }
  .cover.plain { background: none; color: var(--muted); }
  .cover.target { background: var(--elevated); font-weight: 600; }
  .dismiss { position: absolute; top: 8px; right: 8px; display: grid; place-items: center; width: 36px; height: 36px; padding: 0; border: 1px solid var(--border-strong);
    border-radius: var(--radius); background: var(--elevated); color: var(--text); cursor: pointer; }
  .dismiss:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .drop { cursor: pointer; }
  @media (hover: hover) { .dismiss:hover { background: var(--elevated-2); } .drop:hover { background: var(--surface); color: var(--text); } }
  .bigword { font-size: 22px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .track { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; background: var(--border); }
  .fill { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform var(--base) linear; }
  .spin { width: 20px; height: 20px; border: 2px solid var(--border-strong); border-top-color: var(--text); border-radius: 50%; animation: ui-spin .8s linear infinite; }

  /* A title, three lines of words and one row of buttons are kept free in every state. */
  .under-stage { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: start; gap: 8px 16px; max-width: 720px; min-height: 84px; margin-top: 12px; }
  .line { display: grid; gap: 2px; margin: 0; font-size: var(--t-small); line-height: 1.45; color: var(--muted); text-wrap: pretty; font-variant-numeric: tabular-nums; }
  .line strong { font-weight: 600; color: var(--text); }
  .line.bad strong { color: var(--red); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; }
  .acts .ui-btn { min-width: 124px; }
  .limits { max-width: 720px; margin: 8px 0 0; font-size: var(--t-fine); line-height: 1.45; color: var(--muted); }
  .limits span { display: block; }
  .limits .spent { color: var(--text); font-weight: 600; }
  @media (max-width: 639.98px) {
    .under-stage { grid-template-columns: minmax(0, 1fr); }
    .line { min-height: 5.8em; }
    .acts { justify-content: flex-start; }
    .acts .ui-btn { flex: 1 1 0; }
  }

  .ext { color: var(--accent-text); white-space: nowrap; }

  .tiles { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin: 8px 0 0; padding: 0; list-style: none; outline: none; }
  .tiles.off { filter: grayscale(1); opacity: .55; }
  .tile { display: grid; align-content: start; gap: 4px; min-width: 0; padding: 6px; border-radius: var(--radius); }
  .tile.on { background: var(--accent-dim); }
  .pic { position: relative; display: grid; place-items: center; width: 100%; aspect-ratio: 16 / 9; padding: 0; border: 1px solid var(--border-strong); border-radius: var(--radius);
    background: var(--bg); color: var(--muted); overflow: hidden; cursor: pointer; }
  .pic:disabled { cursor: default; }
  .pic.none { background: var(--surface); border-color: var(--border); }
  .pic img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  @media (hover: hover) { .pic:not(:disabled):hover { border-color: var(--muted); } }
  .pic:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .foot { display: flex; align-items: center; justify-content: space-between; gap: 4px; min-width: 0; min-height: 32px; }
  .when { display: flex; align-items: center; gap: 4px; min-width: 0; overflow: hidden; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .on .when { color: var(--accent-text); font-weight: 600; }
  .ui-btn.del { width: 32px; padding: 0; flex: none; }
  /* Delete is a finger tall on touch: an empty place keeps the same room. On a phone three dates still fit in full. */
  :global(html[data-input='touch']) .foot { min-height: 44px; }
  @media (max-width: 479.98px) { .tiles { gap: 4px; } .tile { padding: 4px; } .foot { gap: 0; } .when { gap: 2px; letter-spacing: -.02em; } .ui-btn.del { width: 28px; } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } .fill { transition: none; } }
</style>
