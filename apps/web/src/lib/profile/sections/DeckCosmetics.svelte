<script lang="ts">
  // The Cosmetics tab's cyex deck side (ADR 0064), mirroring the deck's own cosmetics page
  // (cyex deck: CyexCosmetics): one box with the chat preview on top and the store link beside it,
  // then "Badge" (the owned one-time badges as row cards, None first) and "cyex Plus" (status only:
  // the picture and uploads stay in the deck and on cyex.app). A pick saves at once and rolls back
  // with cyex deck's own message. Nothing owned: one line and "Open store". No Twitch linked: one
  // line and "Connect Twitch". cyex deck down: one line and "Try again". It acts for one of the
  // account's Twitch identities; with more than one, the parent's picker says which.
  import { gql, linkUrl } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { reduced } from '$lib/cosmetics/reduced.svelte';
  import type { Look } from '$lib/cosmetics/store.svelte';
  import { display } from '$lib/dpr.svelte';
  import { clean } from '$lib/format';
  import type { DeckCosmeticsFieldsFragment } from '$lib/gql/graphql';
  import { MY_DECK_COSMETICS, PICK_DECK_BADGE } from '$lib/queries';
  import { deckLabel, deckPicture, deckTitle, DECK_PLUS, DECK_STORE, nothingToSet, plusLine } from './deck';

  type Props = {
    /** The Twitch user ID to act for (one of the account's own), or null when none is linked. */
    twitchId: string | null;
    /** The name chat shows. */
    name: string;
    /** The cyex.tv badge and paint, drawn first in the preview (badges stack: cyex.tv, then cyex deck). */
    look: Look;
  };
  let { twitchId, name, look }: Props = $props();

  let view = $state.raw<DeckCosmeticsFieldsFragment | null>(null);
  let failed = $state('');
  let loading = $state(false);
  let saving = $state(false);
  let error = $state('');

  async function load() {
    const id = twitchId;
    if (!id) return;
    loading = true;
    failed = '';
    try {
      const got = (await gql(MY_DECK_COSMETICS, { twitchId: id })).myDeckCosmetics;
      if (id === twitchId) view = got;
    } catch (e) {
      if (id === twitchId) failed = (e as Error)?.message || "cyex deck can't be reached right now.";
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void twitchId;
    view = null;
    error = '';
    void load();
  });

  /** Saves at once: the preview follows now, the answer settles it, a refusal puts the old pick back. */
  async function pick(id: string | null) {
    if (!view || !twitchId || saving || view.picked === id) return;
    const before = view;
    const custom = before.shown.includes('custom') ? ['custom'] : [];
    view = { ...before, picked: id, shown: [...(id ? [id] : []), ...custom] };
    saving = true;
    error = '';
    try {
      const got = (await gql(PICK_DECK_BADGE, { twitchId, badge: id })).pickDeckBadge;
      if (got) view = got;
    } catch (e) {
      view = before;
      error = (e as Error)?.message || 'That didn’t save. Try again.';
    } finally {
      saving = false;
    }
  }

  const src = (images: { size: number; url: string }[], px: number) => deckPicture(images, px, display.dpr || 1);
  const shown = $derived.by(() => {
    if (!view) return [];
    const out: { key: string; title: string; url: string }[] = [];
    for (const id of view.shown.slice(0, 2)) {
      if (id === 'custom') {
        const url = view.plus.live.length ? src(view.plus.live, 18) : null;
        if (url) out.push({ key: id, title: 'cyex Plus', url });
        continue;
      }
      const b = view.badges.find((x) => x.id === id);
      const url = b ? src(!reduced.on && b.animatedImages.length ? b.animatedImages : b.images, 18) : null;
      if (b && url) out.push({ key: id, title: deckTitle(b), url });
    }
    return out;
  });
  const back = () => (typeof location === 'undefined' ? '/' : location.pathname + location.search);
</script>

<div class="deck" aria-busy={loading}>
  {#if !twitchId}
    <div class="box state">
      <span class="note">cyex deck badges belong to a Twitch account. Connect yours to wear them here.</span>
      <a class="btn btn-s btn-primary" href={linkUrl('twitch', back())}><Icon name="twitch" size={16} />Connect Twitch</a>
    </div>
  {:else if failed}
    <div class="box state">
      <span class="note" role="alert">{failed}</span>
      <button type="button" class="btn btn-s" disabled={loading} onclick={() => void load()}>{loading ? 'Trying…' : 'Try again'}</button>
    </div>
  {:else if !view}
    <!-- The box's shape, so nothing moves when it arrives. -->
    <div class="box" role="status" aria-label="Loading cyex deck badges">
      <div class="preview" aria-hidden="true"><span class="blob" style:width="160px" style:height="14px"></span></div>
      <div class="sec" aria-hidden="true">
        <div class="sec-head"><span class="blob" style:width="48px" style:height="12px"></span></div>
        <div class="rows"><span class="blob card"></span><span class="blob card"></span><span class="blob card"></span></div>
      </div>
      <div class="sec" aria-hidden="true"><div class="sec-head"><span class="blob" style:width="72px" style:height="12px"></span></div></div>
    </div>
  {:else if nothingToSet(view)}
    <div class="box">
      <div class="empty">
        <div class="empty-text">
          <strong>No cyex deck badges yet</strong>
          <span class="note">A founder or Prism badge, or your own with Plus.</span>
        </div>
        <a class="btn btn-s btn-primary" href={DECK_STORE} target="_blank" rel="noopener noreferrer">Open store<Icon name="arrow-up-right" size={16} /></a>
      </div>
    </div>
  {:else}
    {@const plus = plusLine(view.plus)}
    <div class="box">
      <!-- What chat shows now: the cyex.tv badge, then the cyex deck badges, with the store beside it. -->
      <div class="preview">
        <span class="line" aria-label="In chat">
          {#if look.badge}<BadgeIcon badge={look.badge} size={18} label />{/if}
          {#each shown as b (b.key)}
            <img class="badge" src={b.url} width="18" height="18" alt={b.title} title={b.title} decoding="async" />
          {/each}
          <span class="who"><PaintedName name={clean(name)} paint={look.paint} font={look.fontId} badge={null} color={look.nameColor ?? null} /></span><span class="said">: hi chat</span>
        </span>
        <a class="store" href={DECK_STORE} target="_blank" rel="noopener noreferrer">Store<Icon name="arrow-up-right" size={14} /></a>
      </div>

      <section class="sec" aria-labelledby="deck-badge-{twitchId}">
        <div class="sec-head"><span class="label" id="deck-badge-{twitchId}">Badge</span></div>
        <div class="rows" role="radiogroup" aria-labelledby="deck-badge-{twitchId}" aria-busy={saving}>
          {#each [null, ...view.badges] as b (b?.id ?? '')}
            {@const id = b?.id ?? null}
            {@const on = view.picked === id}
            <label class="row" class:on>
              <input type="radio" name="deck-badge-{twitchId}" checked={on} aria-disabled={saving || undefined}
                onchange={(e) => { if (saving) { e.currentTarget.checked = on; return; } void pick(id); }} />
              <span class="dot" aria-hidden="true"></span>
              {#if b}
                <img src={src(!reduced.on && b.animatedImages.length ? b.animatedImages : b.images, 28)} width="28" height="28" alt="" decoding="async" />
              {:else}
                <span class="none"><Icon name="ban" size={18} /></span>
              {/if}
              <span class="txt">
                <span class="rn">{b ? deckLabel(b) : 'None'}</span>
                <span class="rs">{b ? 'One-time' : 'No badge'}</span>
              </span>
            </label>
          {/each}
        </div>
      </section>

      <section class="sec" aria-labelledby="deck-plus-{twitchId}">
        <div class="sec-head"><span class="label" id="deck-plus-{twitchId}">cyex Plus</span></div>
        {#if view.plus.active}
          <p class="plus">
            {#if view.plus.live.length}<img class="own" src={src(view.plus.live, 28)} width="28" height="28" alt="Your cyex Plus badge" />{/if}
            <span class="txt"><strong>{plus}</strong><span class="note">Change the picture or the plan on cyex.app.</span></span>
            <a class="btn btn-s" href={DECK_PLUS} target="_blank" rel="noopener noreferrer">Manage on cyex.app<Icon name="arrow-up-right" size={16} /></a>
          </p>
        {:else}
          <p class="locked">
            <Icon name="lock" size={12} /><span class="note">Only with Plus</span>
            <a class="store" href={DECK_STORE} target="_blank" rel="noopener noreferrer">Get it on cyex.app<Icon name="arrow-up-right" size={14} /></a>
          </p>
        {/if}
      </section>

      {#if error}<p class="msg bad" role="alert">{error}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .deck { margin-bottom: 16px; }
  /* One box like the deck's: preview, then a section per row, divided by hairlines. */
  .box { container-type: inline-size; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); }
  .box.state { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; min-height: 52px; padding: 8px 16px; }
  .box.state .note { flex: 1 1 240px; }
  .note { color: var(--muted); font-size: var(--t-small); }
  .empty { display: flex; align-items: center; gap: 12px; padding: 14px 16px; }
  .empty-text { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .preview { display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 8px 16px; border-bottom: 1px solid var(--border); }
  .line { flex: 1; display: flex; align-items: center; gap: 3px; min-width: 0; font-size: var(--t-ui); }
  .badge { flex: none; width: 18px; height: 18px; }
  .who { min-width: 0; margin-left: 1px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 700; }
  .said { flex: none; color: var(--muted); }
  .store { display: inline-flex; flex: none; align-items: center; gap: 4px; min-height: 32px; color: var(--accent-text); font-size: var(--t-small); font-weight: 500; }
  .sec { display: flex; flex-direction: column; gap: 10px; padding: 12px 16px 14px; }
  .sec + .sec { border-top: 1px solid var(--border); }
  .sec-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 24px; }
  .label { color: var(--dim); font-size: var(--t-fine); font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase; }
  /* Row cards like the deck's: radio dot, 28 px picture, name and a second line. */
  .rows { display: grid; gap: 6px; grid-template-columns: repeat(auto-fill, minmax(min(220px, 100%), 1fr)); }
  .row { position: relative; display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 44px; padding: 0 10px; cursor: pointer;
    background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius);
    transition: background-color var(--fast), border-color var(--fast); }
  @media (hover: hover) { .row:hover { border-color: var(--border-strong); } }
  /* The pick is bold with the accent radio, never a filled or outlined box (cyex.tv's picker rule). */
  .row input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: inherit; }
  .row:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .dot { flex: none; width: 16px; height: 16px; box-sizing: border-box; border-radius: 50%; border: 1.5px solid var(--field-border); display: grid; place-items: center; }
  .row.on .dot { border-color: var(--accent-text); }
  .row.on .dot::after { content: ''; width: 8px; height: 8px; border-radius: 50%; background: var(--accent-text); }
  .row img, .none { flex: none; width: 28px; height: 28px; object-fit: contain; }
  .none { display: grid; place-items: center; color: var(--dim); }
  .txt { display: flex; flex-direction: column; min-width: 0; line-height: 1.25; }
  .rn { overflow: hidden; font-size: var(--t-small); font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
  .row.on .rn { color: var(--text); font-weight: 700; }
  .rs { overflow: hidden; color: var(--dim); font-size: var(--t-fine); text-overflow: ellipsis; white-space: nowrap; }
  .plus { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin: 0; }
  .plus .txt { flex: 1 1 200px; }
  .own { flex: none; width: 28px; height: 28px; object-fit: contain; border-radius: var(--radius); }
  .locked { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; margin: 0; color: var(--dim); }
  .msg { margin: 0; padding: 8px 16px; border-top: 1px solid var(--border); font-size: var(--t-small); }
  .bad { color: var(--red); }
  /* Loading: blocks the size of the real layout; reduced motion holds the shimmer still. */
  .blob { display: block; border-radius: var(--radius); background: linear-gradient(90deg, var(--surface-hover) 25%, var(--elevated-2) 50%, var(--surface-hover) 75%);
    background-size: 300% 100%; animation: shimmer 1.4s ease-in-out infinite; }
  .blob.card { height: 44px; }
  @keyframes shimmer { from { background-position: 100% 0; } to { background-position: 0 0; } }
  @media (prefers-reduced-motion: reduce) { .blob { animation: none; } }
  @media (forced-colors: active) { .row.on .dot::after { background: Highlight; } .row.on .dot { border-color: Highlight; } }
  /* Narrow: the empty state's button goes under its text. */
  @container (max-width: 420px) { .empty { flex-direction: column; align-items: flex-start; } }
</style>
