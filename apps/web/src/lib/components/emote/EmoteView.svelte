<script lang="ts">
  import { making, Processing, type Made } from './processing.svelte';
  import ProcessingNote from './ProcessingNote.svelte';
  import { GUEST } from '$lib/chatters';
  import { reducedMotion } from '$lib/media.svelte';
  // The emote page's body, made once per emote (the route keys it by id): the Inspector layout
  // (redesign, 2026/11/21). A breadcrumb back to where you came from, then two columns:
  //   left  the preview: one neutral stage (no ground switch, owner rule) with every size at its
  //         real pixel size, nothing to pick (owner, 2026/11/22): the largest is the focus, the
  //         smaller ones stand beside it on one baseline with just their dimensions; then a line
  //         of chat with the emote in it at chat size, sent by you (your name, paint and badge;
  //         a made-up viewer when signed out), with the message yours to change in place (the
  //         pencil; the emote stays one locked token, EmoteChatLine). Animated emotes play, or show
  //         their still frame under reduced motion (no pause button);
  //   right the name, the creator in their paint and the upload date, flags and tags, the
  //         actions (add to set, edit, more), a grid of facts (channels, trending, public listing and
  //         personal use), then the tabs (Channels, the default: the channels using it with their
  //         set; Activity: what happened to the emote itself; More by the creator; `?tab=` in the
  //         address) with a pager in the tab bar. "Edit emote" opens a pop-up (ADR 0039).
  //         Seasonal (ADR 0063, listed emotes only): its approved seasonal versions by season, and
  //         on a version's page what it is a version of; a version's header also says so
  //         ("Christmas version of X").
  // A deleted emote (staff with emotes.view_deleted only) says so in a banner, and offers no
  // changes: no edit, delete, report or add.
  // Under 900px the columns stack; phones get the actions in a bar fixed to the bottom.
  import { onMount } from 'svelte';
  import { goto, invalidateAll } from '$app/navigation';
  import { ApiError, gql } from '$lib/api';
  import { RESTORE_EMOTE } from '$lib/queries';
  import { page } from '$app/state';
  import EmoteActions from '$lib/components/EmoteActions.svelte';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import { clean, count, date, dateTime } from '$lib/format';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, NO_LOOK, wantLooks } from '$lib/cosmetics/store.svelte';
  import { failed, ready } from '$lib/emote';
  import { can, session } from '$lib/tool/session.svelte';
  import { editorOf, type Grant } from '$lib/profile/data.svelte';
  import { emoteCan } from '$lib/tool/editors';
  import ActivityTab from './ActivityTab.svelte';
  import ChannelsTab from './ChannelsTab.svelte';
  import EmoteChatLine from './EmoteChatLine.svelte';
  import FavoriteButton from './FavoriteButton.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import EditEmoteDialog from './EditEmoteDialog.svelte';
  import { approvalTone, approvalWord, listingNotRequested, listingWord } from './approvals';
  import { REQUEST_EMOTE_LISTING } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import Pager from './Pager.svelte';
  import SeasonalTab from './SeasonalTab.svelte';
  import type { EmoteSeasonal } from './seasonal.svelte';
  import { canReport, detailFile, flagsOf, openToAll, restorable, scaleFiles, tabFrom, tabUrl, tabUrlStale, trust, type Deletion, type EmoteChannel, type PageEmote } from './emote-page';
  import type { PagerState } from './pager';
  import { Viewer } from './viewer.svelte';
  import { bottomBar } from '$lib/tool/bottom-bars.svelte';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import { EMOTE_KEYS } from './keys';

  type Props = {
    emote: PageEmote & { deleted?: Deletion | null };
    more: PageEmote[];
    channels: EmoteChannel[] | null;
    channelCount: number | null;
    back: { href: string; label: string; back: boolean };
    /** Its place among the trending emotes of the last 7 days (top 100), or null. */
    trending?: { rank: number; channels: number } | null;
    /** Its approved seasonal versions, both directions (ADR 0063); null when they didn't load (the tab asks again). */
    seasonal?: EmoteSeasonal | null;
  };
  let { emote: given, more, channels, channelCount, back, trending = null, seasonal = null }: Props = $props();
  // Still being made: the page looks for the files itself and shows them once they are there.
  const processing = new Processing();
  let made = $state<Made | null>(null);
  const e = $derived(made && making(given) ? { ...given, ...made } : given);
  $effect(() => {
    if (making(given) && !given.deleted) return processing.watch(given.id, (m) => (made = m));
  });
  $effect(() => registerShortcuts(EMOTE_KEYS));

  // svelte-ignore state_referenced_locally
  const viewer = new Viewer(e.id);
  onMount(() => void viewer.load());

  const deleted = $derived(e.deleted ?? null);
  // Staff with emotes.restore bring it back within 7 days; after that the button is gone.
  const canRestore = $derived(!!deleted && can('emotes.restore') && restorable(deleted));
  let restoring = $state(false);
  let restoreError = $state('');
  async function restore() {
    if (restoring) return;
    restoring = true;
    restoreError = '';
    try {
      await gql(RESTORE_EMOTE, { id: e.id });
      await invalidateAll();
    } catch (err) {
      restoreError = err instanceof ApiError ? err.message : 'Couldn’t restore this emote. Try again.';
    } finally {
      restoring = false;
    }
  }
  const public_ = $derived(e.state === 'APPROVED' && !deleted);
  // Anyone with the link may see it and add it: also while it waits for review, unless private.
  const open = $derived(openToAll(e) && !deleted && !failed(e));
  // Seasonal versions are for listed emotes only: never private ones.
  const hasSeasonal = $derived(public_ && !e.flags.private);
  // svelte-ignore state_referenced_locally
  let seasonalData = $state<EmoteSeasonal | null>(seasonal);
  const t = $derived(trust(e.state, failed(e)));
  const name = $derived(clean(e.name));
  const ownerName = $derived(e.owner ? clean(e.owner.displayName) : '');
  const flags = $derived(flagsOf(e));
  const uploaded = $derived(date(e.createdAt));
  const detail = $derived(detailFile(e.files));
  const files = $derived(detail ? [...scaleFiles(e.files), detail] : scaleFiles(e.files));
  // The focus: the largest size (8x, 256 px tall, when the original was that large, else 4x). The smaller ones stand beside it.
  const biggest = $derived(files.at(-1));
  const smaller = $derived(files.slice(0, -1));
  const chatFile = $derived(files.find((f) => f.scale === 2) ?? files[0]);
  const hasStillFiles = $derived(e.animated && e.files.some((f) => f.name === '1x_static.webp'));
  const fileUrl = (f: { scale: number; name: string }, frozen: boolean) => (frozen ? `${e.host}/${f.scale}x_static.webp` : `${e.host}/${f.name}`);
  // The creator's name in their paint, as on every tile.
  $effect(() => {
    if (e.owner?.id) wantLooks([e.owner.id]);
  });
  const ownerPaint = $derived(e.owner?.id ? (looks[e.owner.id]?.paint ?? null) : null);
  // The chat line: sent by you when signed in, in your paint and with your badge.
  const me = $derived(session.ended ? null : session.me);
  $effect(() => {
    if (me?.id) wantLooks([me.id]);
  });
  const sender = $derived(me ? clean(me.identities[0]?.displayName) || 'you' : GUEST);
  const senderLook = $derived((me && looks[me.id]) || NO_LOOK);
  // Edit: the owner, editors of the owner's account with Manage on every set (ADR 0014), and staff
  // who may change any emote (the API checks again).
  let grants = $state<readonly Grant[] | null>(null);
  $effect(() => {
    const me = session.me;
    if (!me || !e.owner || e.owner.id === me.id) return;
    editorOf()
      .then((g) => (grants = g))
      .catch(() => {});
  });
  const canEdit = $derived(!deleted && !!session.me && (emoteCan(grants, e.owner?.id, session.me.id, 'EMOTE_MANAGE') || can('emotes.edit_any')));
  // The pop-up is for who may change the emote and for staff who review or transfer it.
  const canOpenEdit = $derived(!deleted && (canEdit || can('emotes.review') || can('emotes.review_personal') || can('emotes.transfer')));
  // Delete, in the More menu: the owner, editors with Manage, and staff with emotes.delete_any (the
  // API checks again). Afterwards the page goes back to where the reader came from.
  const canDelete = $derived(!deleted && !!session.me && (emoteCan(grants, e.owner?.id, session.me.id, 'EMOTE_MANAGE') || can('emotes.delete_any')));
  let actions = $state<EmoteActions>();
  let editDialog = $state<EditEmoteDialog>();
  const onedit = $derived(canOpenEdit ? () => editDialog?.open() : null);
  const approvals = $derived(e.approvals ?? { publicListing: 'PENDING' as const, personalUse: 'PENDING' as const, listingRequested: true });
  // Kept unlisted on upload (ADR 0041, amendment 2): its listing reads "Not requested", and who may
  // edit it can send it to review for a public listing.
  const notRequested = $derived(listingNotRequested(approvals));
  let asking = $state(false);
  async function askListing() {
    asking = true;
    try {
      await gql(REQUEST_EMOTE_LISTING, { id: e.id });
      notify(`${clean(e.name)} went to review for a public listing.`);
      await invalidateAll();
    } catch (err) {
      fail(err);
    } finally {
      asking = false;
    }
  }

  // Motion follows the reader's setting: the still frame under reduced motion, no pause button.
  const reduced = $derived(reducedMotion.matches);
  const frozen = $derived(hasStillFiles && reduced);

  // Channels is always first (the default) and Activity always there (owner, 2026/11/30): an
  // emote no channel uses says so in its tab.
  type TabId = 'channels' | 'activity' | 'seasonal' | 'more';
  const tabs = $derived<{ id: TabId; label: string; short?: string; icon: IconName; n?: string }[]>([
    { id: 'channels' as const, label: 'Channels', icon: 'tv' as const, n: count(channelCount ?? 0) },
    { id: 'activity' as const, label: 'Activity', icon: 'activity' as const },
    ...(hasSeasonal ? [{ id: 'seasonal' as const, label: 'Seasonal', icon: 'calendar' as const, n: seasonalData ? count(seasonalData.versions.length) : undefined }] : []),
    ...(more.length && e.owner ? [{ id: 'more' as const, label: `More by ${ownerName}`, short: 'More', icon: 'grid' as const }] : []),
  ]);
  // The tab lives in the address (`?tab=activity`; the first tab has none), so a link or a reload
  // opens it and back and forward step between tabs. Switching keeps the scroll and the focus.
  const asked = $derived(page.url.searchParams.get('tab'));
  const tab = $derived(tabFrom(asked, tabs.map((x) => x.id)));
  function show(id: TabId, replace = false) {
    if (id === tab) return;
    void goto(tabUrl(page.url, id, tabs[0]?.id), { noScroll: true, keepFocus: true, replaceState: replace });
  }
  // An unknown tab (or the default one spelled out) is tidied to the clean address.
  $effect(() => {
    if (tabs.length && tabUrlStale(asked, tab, tabs[0]?.id)) void goto(tabUrl(page.url, tab ?? '', tabs[0]?.id), { noScroll: true, keepFocus: true, replaceState: true });
  });
  // The Activity tab loads when it is first opened, then keeps its pages while you switch tabs.
  let seen = $state(false);
  let seenSeasonal = $state(false);
  $effect(() => {
    if (tab === 'activity') seen = true;
    if (tab === 'seasonal') seenSeasonal = true;
  });
  let channelPager = $state<PagerState | null>(null);
  let activityPager = $state<PagerState | null>(null);
  const pager = $derived(tab === 'channels' ? channelPager : tab === 'activity' ? activityPager : null);

  // Arrow keys move between the tabs, Home and End jump (one tab stop for the list).
  function tabKey(ev: KeyboardEvent) {
    const i = tabs.findIndex((x) => x.id === tab);
    const to = ev.key === 'ArrowRight' ? i + 1 : ev.key === 'ArrowLeft' ? i - 1 : ev.key === 'Home' ? 0 : ev.key === 'End' ? tabs.length - 1 : null;
    if (to === null) return;
    ev.preventDefault();
    const next = tabs[(to + tabs.length) % tabs.length].id;
    // Arrows walk the tabs without a history entry for each step.
    show(next, true);
    queueMicrotask(() => document.getElementById(`tab-${next}`)?.focus());
  }

  function goBack(ev: MouseEvent) {
    // Back to the browse view the reader came from keeps its scroll and loaded results.
    if (!back.back || ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.button !== 0) return;
    ev.preventDefault();
    history.back();
  }
</script>

<div class="wrap emote with-bar">
  <nav class="crumbs" aria-label="Breadcrumb">
    <a class="back" href={back.href} onclick={goBack}><Icon name="arrow-left" />{back.label}</a>
    <span class="sep" aria-hidden="true">/</span>
    <span class="here" aria-current="page"><bdi>{name}</bdi></span>
  </nav>

  {#if deleted}
    <div class="notice deleted" role="status" data-testid="emote-deleted">
      <Icon name="trash" size={16} /><span class="what"><strong>Deleted</strong> <time datetime={deleted.at}>{dateTime(deleted.at)}</time>{#if deleted.by}{' by '}<a href="/users/{encodeURIComponent(deleted.by.id)}"><bdi>{clean(deleted.by.displayName)}</bdi></a>{/if}. Only staff can open this page; it is in no set and nobody else can find it.{#if canRestore && deleted.restorableUntil}{' '}It can be restored until <time datetime={deleted.restorableUntil}>{dateTime(deleted.restorableUntil)}</time>.{/if}</span>
      {#if canRestore}
        <button class="btn btn-s restore" type="button" disabled={restoring} aria-busy={restoring} onclick={restore}><Icon name="refresh" size={14} />{restoring ? 'Restoring…' : 'Restore emote'}</button>
      {/if}
    </div>
    {#if restoreError}<p class="restore-error" role="alert">{restoreError}</p>{/if}
  {:else if !public_}
    <p class="notice {t.tone}" role="status"><strong>{t.status}.</strong> {failed(e) ? t.line : open ? 'Anyone with the link can view this emote and add it to their channel sets. It isn’t in search yet.' : 'Only you and moderators can view this page.'}</p>
  {/if}

  <div class="cols">
    <section class="left" aria-label="Preview">
      <div class="stage" data-testid="emote-stage">
        {#if ready(e) && biggest}
          <ul class="sizes" aria-label="Sizes">
            {#each smaller as f (f.name)}
              <li class="size" data-scale={f.scale}>
                <span class="pic" style:--w="{f.width}px"><img src={fileUrl(f, frozen)} width={f.width} height={f.height} alt="" /></span>
                <span class="dm"><span class="x">{f.scale}x</span>{f.width} × {f.height}</span>
              </li>
            {/each}
            <li class="size focus" data-scale={biggest.scale}>
              <span class="pic" style:--w="{biggest.width}px"><img class="big" src={fileUrl(biggest, frozen)} width={biggest.width} height={biggest.height} alt={name} fetchpriority="high" /></span>
              <span class="dm"><span class="x">{biggest.scale}x</span>{biggest.width} × {biggest.height}</span>
            </li>
          </ul>
        {:else if failed(e)}
          <div class="failed" data-testid="emote-failed">
            <Icon name="x" size={20} />
            <p class="wait">Couldn’t process this emote. The file may be damaged or in an unsupported format.</p>
            {#if canDelete}<Confirm label="Delete emote" confirm="Click again to delete" onconfirm={() => actions?.remove()} />{/if}
          </div>
        {:else}
          {#if making(e)}<ProcessingNote state={processing} />{:else}<p class="wait">This emote’s files are missing.</p>{/if}
        {/if}
        {#if trending}
          <div class="stage-tools">
            <a class="trend" href="/search?sort=trending" title="{count(trending.channels)} {trending.channels === 1 ? 'channel' : 'channels'} added it in the last 7 days">
              <Icon name="trending" size={14} />Trending <span class="rank">#{trending.rank}</span><span class="sr-only">this week, added by {count(trending.channels)} {trending.channels === 1 ? 'channel' : 'channels'}</span>
            </a>
          </div>
        {/if}
      </div>

      {#if ready(e) && files.length}
        {#if chatFile}
          <EmoteChatLine {sender} {senderLook} emoteName={e.name} src={fileUrl(chatFile, frozen)} alt={name} width={chatFile.width} height={chatFile.height} />
        {/if}
      {/if}
    </section>

    <section class="right" aria-labelledby="emote-name">
      <header class="head">
        <h1 id="emote-name"><bdi>{name}</bdi></h1>
        <p class="by">
          {#if e.owner}
            <a class="creator" href="/users/{e.owner.id}">
              <Avatar src={e.owner.avatar} name={e.owner.displayName} size={22} />
              <span class="sr-only">Uploaded by </span><PaintedName name={ownerName} paint={ownerPaint} font={e.owner?.id ? looks[e.owner.id]?.fontId : null} color={e.owner?.id ? looks[e.owner.id]?.nameColor : null} />
            </a>
          {/if}
          {#if uploaded}<span class="when">{e.owner ? 'uploaded' : 'Uploaded'} <time datetime={e.createdAt}>{uploaded}</time></span>{/if}
        </p>
        {#if hasSeasonal && seasonalData?.versionOf.length}
          <ul class="version-of" data-testid="version-of">
            {#each seasonalData.versionOf as v (v.linkId)}
              <li><Icon name="calendar" size={14} /><span>{v.season.name} version of <a href="/emotes/{encodeURIComponent(v.emote.id)}"><bdi>{clean(v.emote.name)}</bdi></a></span></li>
            {/each}
          </ul>
        {/if}
        {#if flags.length || e.tags.length}
          <div class="labels">
            {#if flags.length}
              <ul class="flags" aria-label="Flags">
                {#each flags as f (f.key)}
                  <li class="flag {f.key}" title={f.tip}><Icon name={f.icon} size={13} />{f.label}<span class="sr-only">: {f.tip}</span></li>
                {/each}
              </ul>
            {/if}
            {#if e.tags.length}
              <ul class="tags" aria-label="Tags">
                {#each e.tags as tag (tag)}
                  <li><a class="tag" href="/search?tag={encodeURIComponent(tag)}"><span class="hash" aria-hidden="true">#</span><bdi>{clean(tag)}</bdi></a></li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}
      </header>

      <div class="head-actions">
        <EmoteActions bind:this={actions} emoteId={e.id} {name} {viewer} picture={e} {onedit} {approvals} addable={open} reportable={!deleted && canReport(e, session.me?.id)} owner={e.owner} deletable={canDelete} afterDelete={back.href} />
        {#if !deleted}<FavoriteButton emoteId={e.id} />{/if}
      </div>

      <dl class="facts">
        {#if channelCount !== null}<div><dt>Channels</dt><dd class="num">{count(channelCount)}</dd></div>{/if}
        {#if trending}<div><dt>Added in 7 days</dt><dd class="num">+{count(trending.channels)}</dd></div>{/if}
        {#if trending}<div><dt>Trending</dt><dd class="num">#{trending.rank}</dd></div>{/if}
        {#if uploaded}<div><dt>Uploaded</dt><dd class="num"><time datetime={e.createdAt}>{uploaded}</time></dd></div>{/if}
        <div data-fact="listing"><dt>Public listing</dt><dd class={notRequested ? 'off' : approvalTone(approvals.publicListing)}>{#if approvals.publicListing === 'APPROVED'}<Icon name="check" size={12} stroke={2.4} />{/if}{listingWord(approvals)}</dd></div>
        <div data-fact="personal"><dt>Personal use</dt><dd class={approvalTone(approvals.personalUse)}>{#if approvals.personalUse === 'APPROVED'}<Icon name="check" size={12} stroke={2.4} />{/if}{approvalWord(approvals.personalUse)}</dd></div>
      </dl>
      {#if notRequested && canEdit}
        <p class="ask-listing" data-testid="ask-listing">
          <span class="ui-hint">Kept unlisted by choice: not in the review queue, so a listing decision can’t cost upload standing.</span>
          <button type="button" class="ui-btn secondary small" disabled={asking} onclick={askListing}>Ask for public listing</button>
        </p>
      {/if}

      {#if tabs.length}
        <section class="tabbed" aria-label="Channels, activity, seasonal versions, and more by the creator">
          <div class="tabbar">
            <div class="tablist" role="tablist" aria-label="Sections">
              {#each tabs as x (x.id)}
                <button
                  type="button"
                  role="tab"
                  id="tab-{x.id}"
                  class="tabbtn"
                  aria-selected={tab === x.id}
                  aria-controls="panel-{x.id}"
                  tabindex={tab === x.id ? 0 : -1}
                  onclick={() => show(x.id)}
                  onkeydown={tabKey}
                ><Icon name={x.icon} size={16} />{#if x.short}<span class="long"><bdi>{x.label}</bdi></span><span class="short">{x.short}</span>{:else}{x.label}{/if}{#if x.n}<span class="n">{x.n}</span>{/if}</button>
              {/each}
            </div>
            {#if pager}
              <Pager label="{tab === 'channels' ? 'Channels' : 'Activity'} pages" {...pager} />
            {:else if tab === 'more' && e.owner}
              <a class="link" href="/users/{e.owner.id}">
                See all
                <svg class="arrow" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 8h10M9 4l4 4-4 4" /></svg>
              </a>
            {/if}
          </div>
          <div role="tabpanel" id="panel-channels" aria-labelledby="tab-channels" hidden={tab !== 'channels'}>
            <ChannelsTab emoteId={e.id} name={e.name} first={channels} bind:pager={channelPager} />
          </div>
          {#if seen}
            <div role="tabpanel" id="panel-activity" aria-labelledby="tab-activity" hidden={tab !== 'activity'}>
              <ActivityTab emoteId={e.id} name={e.name} owner={e.owner ?? null} bind:pager={activityPager} />
            </div>
          {/if}
          {#if hasSeasonal && seenSeasonal}
            <div role="tabpanel" id="panel-seasonal" aria-labelledby="tab-seasonal" hidden={tab !== 'seasonal'}>
              <SeasonalTab emote={e} bind:data={seasonalData} />
            </div>
          {/if}
          {#if more.length && e.owner}
            <div role="tabpanel" id="panel-more" aria-labelledby="tab-more" hidden={tab !== 'more'}>
              <EmoteGrid items={more} creator={false} skeletons={0} label="More by {ownerName}" />
            </div>
          {/if}
        </section>
      {/if}
    </section>
  </div>

  {#if canOpenEdit}<EditEmoteDialog bind:this={editDialog} emote={e} {canEdit} />{/if}

  <div class="bar" use:bottomBar>
    <EmoteActions emoteId={e.id} {name} {viewer} variant="bar" picture={e} {onedit} {approvals} addable={open} reportable={!deleted && canReport(e, session.me?.id)} owner={e.owner} deletable={canDelete} afterDelete={back.href} />
    {#if !deleted}<FavoriteButton emoteId={e.id} />{/if}
  </div>
</div>

<style>
  p { margin: 0; }
  .emote { padding-bottom: clamp(24px, 4vw, 48px); }

  /* The breadcrumb: where you came from, then this emote. */
  .crumbs { display: flex; align-items: center; gap: 8px; min-width: 0; min-height: 56px; font-size: var(--t-small); color: var(--muted); }
  .back { flex: none; display: inline-flex; align-items: center; gap: 6px; min-height: 40px; color: var(--muted); font-weight: 600;
    transition: color var(--fast); }
  .back :global(.icon) { transition: transform var(--dur-move) var(--ease); }
  .sep { color: var(--dim); }
  .here { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .notice { margin-bottom: 16px; padding: 12px 16px; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface);
    font-size: var(--t-small); max-width: 72ch; }
  .notice strong { font-weight: 600; }
  .notice.deleted { display: flex; flex-wrap: wrap; align-items: flex-start; gap: 10px; border-color: var(--red); color: var(--text); }
  .notice.deleted .what { flex: 1 1 24ch; min-width: 0; }
  .notice.deleted .restore { flex: none; margin-left: auto; }
  .restore-error { margin: -8px 0 16px; color: var(--red); font-size: var(--t-small); }
  .notice.deleted :global(.icon) { flex: none; margin-top: 2px; color: var(--red); }
  .notice.deleted time { font-variant-numeric: tabular-nums; }
  .notice.deleted a { color: var(--text); font-weight: 600; text-decoration: underline; text-underline-offset: 3px; }

  .cols { display: grid; grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr); gap: 32px; align-items: start; }
  .left { display: grid; gap: 12px; min-width: 0; position: sticky; top: calc(var(--top-h) + 16px); }
  .right { display: grid; gap: 20px; min-width: 0; }

  /* The stage: one neutral ground (the surface), every size at its real pixel size on one
     baseline, smallest first; the largest is the focus (full colour, bold caption), the smaller
     ones step back. Nothing here is a control. */
  .stage { position: relative; display: grid; place-items: center; min-height: clamp(240px, 28vw, 380px); padding: 56px 24px 24px;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .sizes { list-style: none; margin: 0; padding: 0; max-width: 100%; display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: center;
    gap: 20px clamp(16px, 3vw, 40px); }
  .size { display: grid; justify-items: center; gap: 12px; max-width: 100%; min-width: 0; }
  .pic { display: grid; place-items: end center; width: min(var(--w), 100%); max-width: 100%; }
  .pic img { display: block; max-width: 100%; height: auto; }
  .size:not(.focus) .pic { opacity: .72; }
  .dm { display: inline-flex; align-items: baseline; justify-content: center; gap: 6px; padding-top: 8px; min-width: 56px;
    border-top: 1px solid var(--border-strong); font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .x { font-size: var(--t-small); font-weight: 600; color: var(--muted); }
  .focus .x { font-weight: 700; color: var(--text); }
  .focus .dm { color: var(--text); }
  .failed { display: grid; justify-items: center; gap: 12px; color: var(--red); }
  .wait:not(.notice) { color: var(--muted); font-size: var(--t-small); text-align: center; max-width: 32ch; }
  .stage-tools { position: absolute; top: 10px; right: 10px; display: flex; align-items: center; gap: 8px; }
  .trend { position: relative; display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; border: 1px solid var(--border-strong);
    border-radius: var(--radius-btn); background: var(--surface); font-size: var(--t-small); font-weight: 600; color: var(--text);
    transition: border-color var(--fast); white-space: nowrap; }
  .trend::after { content: ''; position: absolute; inset: -8px 0; } /* 44px to hit */
  .trend :global(.icon) { color: var(--accent-text); }
  .trend .rank { font-variant-numeric: tabular-nums; color: var(--accent-text); }


  /* The right column. */
  .right > .head, .right > .tabbed { padding: 16px; border: 1px solid var(--border);
    background: var(--surface); border-radius: var(--radius-card); }
  .right > .facts { background: var(--surface); }
  .head-actions, .crumbs, .left :global(.chat) { background: var(--bg); }
  .head { display: grid; gap: 10px; min-width: 0; }
  h1 { font-size: var(--t-page); line-height: 1.15; letter-spacing: -.02em; overflow-wrap: anywhere; }
  .by { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; font-size: var(--t-small); color: var(--muted); min-width: 0; }
  .creator { display: inline-flex; align-items: center; gap: 8px; min-width: 0; max-width: 100%; font-weight: 600; color: var(--text); }
  .creator :global(.pn) { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { font-variant-numeric: tabular-nums; white-space: nowrap; }
  .labels { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; }
  .flags, .tags { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; }
  .flags { gap: 4px 12px; }
  .flag { display: inline-flex; align-items: center; gap: 5px; font-size: var(--t-small); font-weight: 500; color: var(--muted); }
  .flag :global(.icon) { color: var(--dim); }
  .flag.unlisted, .flag.private { color: var(--text); }
  .flag.unlisted :global(.icon), .flag.private :global(.icon) { color: var(--accent-text); }
  .tags { gap: 6px; }
  .tag { display: inline-flex; align-items: center; gap: 1px; height: 26px; padding: 0 9px; border-radius: var(--radius);
    background: var(--neutral-chip, var(--surface-2)); color: var(--text); font-size: var(--t-fine); font-weight: 600; transition: background-color var(--fast); }
  .hash { color: var(--dim); }
  .head-actions { display: flex; align-items: flex-start; gap: 8px; }
  .head-actions :global(.actions-row) { justify-content: flex-start; min-width: 0; }
  .version-of { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
  .version-of li { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: var(--t-small); color: var(--muted); }
  .version-of li :global(.icon) { flex: none; color: var(--dim); }
  .version-of a { color: var(--text); font-weight: 600; text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; overflow-wrap: anywhere; }
  @media (hover: hover) { .version-of a:hover { text-decoration-color: currentColor; } }

  /* The facts: label and value cells sharing hairlines. */
  /* Cells grow to fill their row, so a short last row never leaves empty slots (4 to 6 facts). */
  .facts { margin: 0; display: flex; flex-wrap: wrap; border: 1px solid var(--border);
    border-radius: var(--radius-card); overflow: hidden; }
  /* Hairlines right of and under every cell; the frame clips the outer ones, so a short last row leaves no grey gap. */
  .facts > div { flex: 1 1 120px; display: grid; align-content: start; gap: 2px; padding: 10px 12px; min-width: 0; box-shadow: 1px 0 0 var(--border), 0 1px 0 var(--border); }
  dt { font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  dd { margin: 0; display: inline-flex; align-items: center; gap: 4px; font-size: var(--t-ui); font-weight: 600; min-width: 0; overflow-wrap: anywhere; }
  dd.num { font-variant-numeric: tabular-nums; }
  dd.ok :global(.icon) { color: var(--accent-text); }
  dd.wait, dd.off { color: var(--muted); }
  .ask-listing { margin: 8px 0 0; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; }

  /* The tabs: a strip over hairline-ruled rows. */
  .tabbed { min-width: 0; }
  /* The tabs keep their full width; the pager (or See all) wraps under them, right-aligned, when the two don't fit. */
  .tabbar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0 12px; min-height: 44px; border-bottom: 1px solid var(--border); margin-bottom: 4px; }
  .tabbar > :global(:not(.tablist)) { margin-left: auto; }
  .tablist { display: flex; max-width: 100%; gap: 4px; padding: 3px; margin: -3px -3px -3px -13px; overflow-x: auto; scrollbar-width: none; min-width: 0; }
  .tabbtn { display: inline-flex; align-items: center; gap: 8px; height: var(--ctl-h); padding: 0 10px; border: 0; border-radius: var(--radius-btn);
    background: none; color: var(--muted); font: inherit; font-size: var(--t-ui); font-weight: 500; white-space: nowrap; cursor: pointer;
    transition: color var(--fast); touch-action: manipulation; }
  .tabbtn[aria-selected='true'] { color: var(--text); font-weight: 600; }
  .tabbtn :global(.icon) { color: var(--dim); }
  .tabbtn[aria-selected='true'] :global(.icon) { color: var(--accent-text); }
  .long { max-width: 22ch; overflow: hidden; text-overflow: ellipsis; }
  .n { color: var(--dim); font-variant-numeric: tabular-nums; font-size: var(--t-small); }
  .tabbtn[aria-selected='true'] .n { color: var(--muted); }
  .tabbtn:focus-visible { outline-offset: -2px; }
  .tabbar .link { flex: none; white-space: nowrap; }
  svg.arrow { fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }

  .bar { display: none; }
  .short { display: none; }

  @media (hover: hover) {
    .back:hover { color: var(--text); }
    .back:hover :global(.icon) { transform: translateX(-3px); }
    .creator:hover :global(bdi) { text-decoration: underline; text-underline-offset: 3px; }
    .trend:hover { border-color: var(--accent-border); }
    .tag:hover { background: var(--surface-hover); }
    .tabbtn:hover:not([aria-selected='true']) { color: var(--text); }
  }
  :global(html[data-input='touch']) .back, :global(html[data-input='touch']) .tabbtn { min-height: 44px; }
  :global(html[data-input='touch']) .tag { height: 36px; }

  @media (max-width: 899.98px) {
    .cols { grid-template-columns: minmax(0, 1fr); gap: 20px; }
    .left { position: static; }
  }
  @media (max-width: 639.98px) {
    .stage { padding: 52px 12px 20px; }
    /* Phones: the largest on its own row on top (then 4x on its own when there is an 8x), the smaller ones under it. */
    .size[data-scale='4'] { order: -1; flex-basis: 100%; }
    .size.focus { order: -2; flex-basis: 100%; }
    .long { display: none; }
    .short { display: inline; }
    .tablist { gap: 0; }
    .tabbtn { padding: 0 8px; gap: 6px; }
    .facts > div { flex-basis: 40%; }
  }

  /* Phones: the actions move to a bar fixed to the bottom of the screen, above the home indicator.
     The page ends higher, so the bar never covers the footer. */
  @media (max-width: 719.98px) {
    :global(html:has(.emote.with-bar)) { scroll-padding-bottom: 88px; }
    :global(body:has(.emote.with-bar)) { padding-bottom: calc(65px + env(safe-area-inset-bottom, 0px)); }
    .head-actions { display: none; }
    .bar { display: flex; align-items: center; gap: 8px; position: fixed; left: 0; right: 0; bottom: 0; z-index: var(--z-nav);
      padding: 10px var(--page-pad) calc(10px + env(safe-area-inset-bottom, 0px));
      border-top: 1px solid var(--border); background: var(--bg); }
    .bar > :global(.actions-row) { flex: 1; min-width: 0; }
    .bar :global(.fav .ib) { width: 44px; height: 44px; }
  }
  @media (max-width: 719.98px) and (max-height: 500px) {
    .bar { position: static; margin-inline: calc(-1 * var(--page-pad)); border-bottom: 1px solid var(--border); }
    :global(body:has(.emote.with-bar)) { padding-bottom: 0; }
  }
  @media (max-width: 719.98px) and ((prefers-reduced-transparency: reduce) or (prefers-contrast: more)) {
    .bar { background: var(--bg); backdrop-filter: none; -webkit-backdrop-filter: none; border-top-color: var(--border-strong); }
  }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .back :global(.icon) { transition: none; } }
</style>
