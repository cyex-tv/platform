<script lang="ts">
  // Admin: the shop's pause switch and its banner (shop.manage or shop.status, ADR 0076).
  // - Pause: one switch, saved at once. While it is on, Buy, Gift, Add to cart and Checkout are off
  //   on /shop and the API refuses new checkouts (one item or cart); payments of checkouts made
  //   before still go through, and subscriptions and redeem codes aren't affected.
  // - Banner: one line at the top of /shop only, with an optional link, a tone, on or off, and an
  //   optional start and end, with a live preview. Visitors can close it; changing its text, link
  //   or tone shows it again to those who did. Remove takes it away.
  // Every change is audited.
  import { tick } from 'svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { gql } from '$lib/api';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { zoneLabel } from '$lib/admin/zone';
  import Segmented from '$lib/components/Segmented.svelte';
  import { dateTime, fromLocalInput, toLocalInput } from '$lib/format';
  import type { ShopBannerTone, ShopSettingsFieldsFragment } from '$lib/gql/graphql';
  import { SET_SHOP_BANNER, SET_SHOP_PAUSED, SHOP_SETTINGS } from '$lib/queries';
  import { safeLink } from '$lib/shell/announcement';
  import Gate from '$lib/shop/Gate.svelte';
  import { staffMessage } from '$lib/shop/shop';
  import ShopNotice from '$lib/shop/ShopNotice.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  const dateId = $props.id();

  const TEXT_MAX = 200;
  const TONES: { value: ShopBannerTone; label: string; icon: 'message-square' | 'bell' | 'flag' }[] = [
    { value: 'NEUTRAL', label: 'Neutral', icon: 'message-square' },
    { value: 'INFO', label: 'Info', icon: 'bell' },
    { value: 'WARNING', label: 'Warning', icon: 'flag' },
  ];

  let saved = $state<ShopSettingsFieldsFragment | null>(null);
  let text = $state('');
  let linkUrl = $state('');
  let tone = $state<ShopBannerTone>('INFO');
  let enabled = $state(true);
  let starts = $state('');
  let ends = $state('');
  let tried = $state(false);
  let saving = $state(false);
  let pausing = $state(false);
  let removing = $state(false);
  let problem = $state<string | null>(null);
  let form = $state<HTMLFormElement>();

  function take(s: ShopSettingsFieldsFragment) {
    saved = s;
    const b = s.banner;
    text = b?.text ?? '';
    linkUrl = b?.linkUrl ?? '';
    tone = b?.tone ?? 'INFO';
    enabled = b?.enabled ?? true;
    starts = b?.startsAt ? toLocalInput(b.startsAt) : '';
    ends = b?.endsAt ? toLocalInput(b.endsAt) : '';
    tried = false;
    problem = null;
  }

  const L = loader(async ({ fetch }) => {
    const r = await gql(SHOP_SETTINGS, {}, fetch);
    take(r.shopSettings);
    return r;
  });

  const snapshot = () => JSON.stringify([text.trim(), linkUrl.trim(), tone, enabled, starts, ends]);
  const savedSnapshot = $derived.by(() => {
    const b = saved?.banner;
    return JSON.stringify([b?.text ?? '', b?.linkUrl ?? '', b?.tone ?? 'INFO', b?.enabled ?? true, b?.startsAt ? toLocalInput(b.startsAt) : '', b?.endsAt ? toLocalInput(b.endsAt) : '']);
  });
  const dirty = $derived(saved !== null && snapshot() !== savedSnapshot);

  const errors = $derived({
    text: tried && (!text.trim() || [...text.trim()].length > TEXT_MAX || /[\r\n]/.test(text)) ? `Enter one line of 1 to ${TEXT_MAX} characters.` : null,
    link: tried && linkUrl.trim() && !safeLink(linkUrl) ? 'Use an https:// URL or a cyex.tv path like /shop.' : null,
    ends:
      tried && ends && Date.parse(ends) <= Date.now()
        ? 'Choose a future time, or leave empty.'
        : tried && ends && starts && Date.parse(ends) <= Date.parse(starts)
          ? 'Choose an end time after the start.'
          : null,
  });
  const invalid = $derived(Object.values(errors).some(Boolean));

  /** Where the saved banner stands, in a word. */
  const bannerState = $derived.by(() => {
    const b = saved?.banner;
    if (!b) return 'None';
    if (saved?.bannerLive) return 'Showing on /shop';
    if (!b.enabled) return 'Off';
    if (b.startsAt && Date.parse(b.startsAt) > Date.now()) return 'Scheduled';
    return 'Ended';
  });

  async function setPaused(next: boolean) {
    if (pausing) return;
    pausing = true;
    try {
      const r = (await gql(SET_SHOP_PAUSED, { paused: next })).setShopPaused;
      if (saved) saved = { ...saved, paused: r.paused, pausedAt: r.pausedAt, updatedAt: r.updatedAt, updatedBy: r.updatedBy };
      notify(next ? 'Shop paused. New checkouts are off.' : 'Shop resumed. Checkouts are on again.');
    } catch (e) {
      fail(e);
    } finally {
      pausing = false;
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    problem = null;
    if (invalid) {
      await tick();
      form?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    try {
      const input = { text: text.trim(), linkUrl: linkUrl.trim() || null, tone, enabled, startsAt: fromLocalInput(starts), endsAt: fromLocalInput(ends) };
      const r = (await gql(SET_SHOP_BANNER, { input })).setShopBanner;
      take(r);
      notify(r.bannerLive ? 'Banner saved. It shows on the shop now.' : 'Banner saved.');
    } catch (err) {
      problem = staffMessage(err);
    } finally {
      saving = false;
    }
  }

  async function remove() {
    removing = true;
    try {
      take((await gql(SET_SHOP_BANNER, { input: null })).setShopBanner);
      notify('Banner removed.');
    } catch (err) {
      fail(err);
    } finally {
      removing = false;
    }
  }

  const preview = $derived(text.trim() ? { text: text.trim(), linkUrl: safeLink(linkUrl) ? linkUrl.trim() : null, tone, version: 0, enabled, startsAt: null, endsAt: null } : null);
</script>

<svelte:head><title>Shop status - Admin - cyex.tv</title></svelte:head>

<Gate permission="shop.status" any={['shop.manage']}>
  <Bar title="Shop status" count={saved ? (saved.paused ? 'Paused' : 'Open') : null} />

  <LoadGate source={L} label="Loading shop status…">
    {#snippet children()}
      {#if saved}
        <div class="page">
          <section class="adm-sec" aria-labelledby="pause-h">
            <h2 class="adm-label" id="pause-h">Pause</h2>
            <label class="row" for="shop-paused">
              <span class="txt">
                <span class="lbl">Pause the shop</span>
                <span class="hint" id="shop-paused-hint">Turns off Buy, Gift, Add to cart and Checkout on the shop, and the API refuses new checkouts. Payments already made still go through. Subscriptions and redeem codes keep working.</span>
              </span>
              <input class="ui-switch" type="checkbox" role="switch" id="shop-paused" aria-label="Pause the shop" aria-describedby="shop-paused-hint" checked={saved.paused} disabled={pausing} onchange={(e) => setPaused(e.currentTarget.checked)} />
            </label>
            {#if saved.paused}<p class="state warn" role="status">Paused{#if saved.pausedAt}{' since '}<span class="adm-num">{dateTime(saved.pausedAt)}</span>{/if}. The shop shows a notice that buying is off.</p>{/if}
          </section>

          <section class="adm-sec" aria-labelledby="banner-h">
            <h2 class="adm-label" id="banner-h">Banner <span class="n">{bannerState}</span></h2>
            <p class="hint">One line at the top of the shop page only. Visitors can close it; changing its text, link or tone shows it to them again.</p>
            <div class="pv" aria-label="Preview">
              {#if preview}<ShopNotice paused={false} banner={preview} closed={null} preview />{:else}<p class="hint empty">Write a line to see the preview.</p>{/if}
            </div>
            <form bind:this={form} onsubmit={save} novalidate>
              <label class="adm-lv">
                <span class="l">Text<small><span class="adm-num">{[...text.trim()].length}</span> of {TEXT_MAX}</small></span>
                <span class="v">
                  <input class="ui-input" bind:value={text} aria-invalid={errors.text ? 'true' : undefined} />
                  {#if errors.text}<span class="ui-error">{errors.text}</span>{/if}
                </span>
              </label>
              <label class="adm-lv">
                <span class="l">Link<small>Optional</small></span>
                <span class="v">
                  <input class="ui-input" bind:value={linkUrl} placeholder="/help" autocomplete="off" aria-invalid={errors.link ? 'true' : undefined} />
                  {#if errors.link}<span class="ui-error">{errors.link}</span>{/if}
                </span>
              </label>
              <div class="adm-lv">
                <span class="l">Tone</span>
                <span class="v"><Segmented label="Tone" options={TONES} value={tone} onchange={(v) => (tone = v)} size="s" /></span>
              </div>
              <label class="adm-lv">
                <span class="l">Show it</span>
                <span class="v"><input class="ui-switch" type="checkbox" role="switch" aria-label="Show the banner" bind:checked={enabled} /></span>
              </label>
              <div class="adm-lv">
                <label class="l" for="{dateId}-starts">Starts<small>Empty: now · {zoneLabel()}</small></label>
                <span class="v"><DateInput id="{dateId}-starts" class="ui-input" type="datetime-local" bind:value={starts} /></span>
              </div>
              <div class="adm-lv">
                <label class="l" for="{dateId}-ends">Ends<small>Empty: no end · {zoneLabel()}</small></label>
                <span class="v">
                  <DateInput id="{dateId}-ends" class="ui-input" type="datetime-local" bind:value={ends} aria-invalid={errors.ends ? 'true' : undefined} />
                  {#if errors.ends}<span class="ui-error">{errors.ends}</span>{/if}
                </span>
              </div>
              {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
              <div class="adm-acts row acts">
                <button class="ui-btn primary small" type="submit" disabled={saving || (!dirty && !!saved.banner)}>{saving ? 'Saving…' : 'Save banner'}</button>
                {#if dirty && saved.banner}<button class="ui-btn secondary small" type="button" disabled={saving} onclick={() => saved && take(saved)}>Discard</button>{/if}
                {#if saved.banner}<Confirm small label="Remove banner" confirm="Click again to remove" busy={removing} onconfirm={remove} />{/if}
              </div>
            </form>
          </section>

          {#if saved.updatedAt}
            <p class="hint meta">Last changed {dateTime(saved.updatedAt)}{#if saved.updatedBy}{' by '}<bdi>{saved.updatedBy.displayName}</bdi>{/if}.</p>
          {/if}
        </div>
      {/if}
    {/snippet}
  </LoadGate>
</Gate>

<style>
  p { margin: 0; }
  .page { display: grid; gap: 24px; width: 100%; max-width: 760px; justify-self: start; margin-inline: 0 auto; }
  .adm-sec { display: grid; gap: 10px; }
  .n { margin-left: 6px; font-weight: 600; letter-spacing: 0; text-transform: none; color: var(--muted); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 11px 0; border-block: 1px solid var(--border); cursor: pointer; }
  .txt { display: grid; gap: 2px; min-width: 0; }
  .lbl { font-size: var(--t-small); font-weight: 600; }
  .hint { font-size: var(--t-fine); line-height: 1.5; color: var(--muted); }
  .state { font-size: var(--t-small); }
  .state.warn { color: var(--yellow, var(--text)); font-weight: 600; }
  .pv { min-height: 46px; }
  .pv :global(.notices) { margin-bottom: 0; }
  .empty { padding: 12px 0; border-block: 1px dashed var(--border); text-align: center; }
  form { display: grid; }
  .adm-lv { grid-template-columns: 112px minmax(0, 1fr); align-items: start; padding: 8px 0; }
  .adm-lv > .l { padding-top: 7px; }
  .adm-lv > .v { display: grid; gap: 4px; justify-items: start; }
  .adm-lv > .v .ui-input { width: 100%; }
  .adm-lv > .v :global(.ui-input.di) { width: 100%; font-family: var(--font-mono); font-size: var(--t-small); }
  .acts { padding-top: 8px; }
  .problem { margin: 0 0 8px; font-size: var(--t-small); color: var(--red); }
  .meta { color: var(--dim); }
  @media (max-width: 639.98px) { .adm-lv { grid-template-columns: minmax(0, 1fr); } .adm-lv > .l { padding-top: 0; } }
</style>
