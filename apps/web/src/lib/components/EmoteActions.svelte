<script lang="ts">
  // An emote's actions, kept together: Add to set (the sets on your own channels first, marked "On
  // your channel"; a set that doesn't hold the emote adds it under its own name in one click, one
  // that holds it shows its names there and opens "Names in <set>", as does every row's pencil), Edit for the owner and for staff (`onedit` opens the edit pop-up; a personal
  // set is disabled, with the reason, until the emote is approved for personal use), and a More menu with Copy link, Copy image link
  // (the CDN file by format and size, in the same panel), Hide for me and
  // Hide everything by the creator (signed in; Show again once hidden), Report (opens in the same
  // panel), Merge for staff and Delete emote for who may delete it (confirmed in a bubble). Download is its own
  // icon button beside More.
  // Signed out, "Add to set" becomes "Sign in to add". `variant="bar"` is the phone's fixed bar
  // (44px targets, Add to set takes the width, Edit and More shrink to icons). Pass the page's
  // `viewer` so every copy of the actions shares one sign-in check.
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { gql } from '$lib/api';
  import { DELETE_EMOTE } from '$lib/queries';
  import { clean, iso } from '$lib/format';
  import { useCopied } from '$lib/clipboard.svelte';
  import Icon from './Icon.svelte';
  import { unreachableMessage } from './problem';
  import Name from './Name.svelte';
  import SwapIcon from './SwapIcon.svelte';
  import Popover from './Popover.svelte';
  import EmoteDownload from './emote/EmoteDownload.svelte';
  import EmoteLinks from './emote/EmoteLinks.svelte';
  import type { PageEmote } from './emote/emote-page';
  import MergeEmoteDialog from './emote/MergeEmoteDialog.svelte';
  import ReportForm from './emote/ReportForm.svelte';
  import { Viewer } from './emote/viewer.svelte';
  import { roving } from './roving';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { can, session } from '$lib/tool/session.svelte';
  import { setsHref } from '$lib/profile/rows';
  import { notify } from '$lib/tool/notices.svelte';
  import { listError, personal } from '$lib/personal/lists.svelte';
  import { personalBlock, type Approvals } from './emote/approvals';

  type Props = {
    emoteId: string;
    name: string;
    viewer?: Viewer;
    variant?: 'head' | 'bar';
    picture?: Pick<PageEmote, 'host' | 'animated' | 'files'>;
    /** Opens the edit pop-up, for people allowed to change the emote; no Edit button without it. */
    onedit?: (() => void) | null;
    /** The emote's approvals: a personal set takes it only once personal use is approved. */
    approvals?: Approvals | null;
    /** Whether the emote can be added to sets (approved and public); otherwise only Edit and More. */
    addable?: boolean;
    /** Whether Report is offered (approved emotes). */
    reportable?: boolean;
    /** The creator, for "Hide everything by …". */
    owner?: { id: string; displayName: string } | null;
    /** The emote page's path, when the actions sit elsewhere (the profile's emote panel): Copy link copies it. */
    path?: string;
    /** Whether the viewer may delete the emote: its owner, an editor with Manage, or `emotes.delete_any` (the API checks again). */
    deletable?: boolean;
    /** Where to go once the emote is deleted. */
    afterDelete?: string;
  };
  let { emoteId, name, viewer: given, variant = 'head', picture, onedit = null, approvals = null, addable = true, reportable = true, owner = null, path, deletable = false, afterDelete = '/' }: Props = $props();

  // svelte-ignore state_referenced_locally
  const viewer = given ?? new Viewer(emoteId);
  onMount(() => void viewer.load());

  let addOpen = $state(false);
  let moreOpen = $state(false);
  let mode = $state<'menu' | 'report' | 'links'>('menu');
  const linkCopy = useCopied();
  const shown = $derived(clean(name));
  const canMerge = $derived(can('emotes.merge'));
  let mergeDialog = $state<MergeEmoteDialog>();
  // The menu (a sheet on phones) closes first, so the pop-up opens on a clear page.
  async function openMerge() {
    moreOpen = false;
    await tick();
    mergeDialog?.open();
  }
  const canDownload = $derived(!!picture && picture.files.length > 0);
  /** "Names in <set>" for this emote; the set picker closes first. */
  function openNamesIn(setId: string, start?: string) {
    addOpen = false;
    viewer.names(setId, { name, owner: owner?.displayName ?? null, picture: picture ?? null }, start);
  }

  const signIn = $derived(`/signin?back=${encodeURIComponent(page.url.pathname)}`);
  const link = () => page.url.origin + (path ?? page.url.pathname);
  const said = $derived(
    linkCopy.copied ? 'Link copied' : linkCopy.failed ? 'Couldn’t copy' : '',
  );
  // What adding to a set did, in one short line (not the whole list read out again).
  const setName = (id: string | null) => clean(viewer.own.find((s) => s.id === id)?.name ?? '');
  const addSaid = $derived(
    viewer.adding ? `Adding to ${setName(viewer.adding)}…` : viewer.added ? `Added to ${setName(viewer.added)}` : '',
  );
  $effect(() => personal.ensure());
  const signedIn = $derived(!!session.me);
  const hidden = $derived(personal.hiddenEmotes.has(emoteId));
  const creatorHidden = $derived(!!owner && personal.hiddenCreators.has(owner.id));
  const creatorName = $derived(clean(owner?.displayName ?? ''));
  const canHideCreator = $derived(!!owner && owner.id !== session.me?.id);
  async function run(change: () => Promise<unknown>, done: string) {
    moreOpen = false;
    try {
      await change();
      notify(done);
    } catch (e) {
      notify(listError(e), true);
    }
  }
  // Delete asks first, in the confirm bubble.
  let deleting = $state(false);
  export async function remove() {
    if (deleting) return;
    deleting = true;
    try {
      await gql(DELETE_EMOTE, { id: emoteId });
      moreOpen = false;
      notify(`${shown} deleted.`);
      await goto(afterDelete, { replaceState: true });
    } catch (e) {
      notify(listError(e), true);
    } finally {
      deleting = false;
    }
  }
  const moreWidth = $derived(mode === 'report' ? '340px' : mode === 'links' ? '248px' : signedIn && canHideCreator ? '280px' : canMerge ? '260px' : '220px');
</script>

<div class="actions-row {variant}">
  {#if addable}
    {#if viewer.who === 'out'}
      <a class="btn btn-primary btn-s add" href={signIn}><Icon name="enter" />Sign in to add</a>
    {:else}
      <Popover label="Add {iso(name)} to a set" bind:open={addOpen} sheet width="300px">
        {#snippet trigger(props)}
          <button class="btn btn-primary btn-s add" type="button" {...props}><Icon name="plus" />Add to set</button>
        {/snippet}
        <div class="sets">
          <p class="sr-only" role="status">{addSaid}</p>
          {#if viewer.who === 'loading'}
            <p class="note fine">Loading your sets…</p>
          {:else if viewer.who === 'none'}
            <p class="note fine">{unreachableMessage()}</p>
          {:else if viewer.own.length === 0}
            <p class="note fine">You don’t have any sets yet. <a class="link" href={setsHref(session.me?.id)}>Create one</a></p>
          {:else}
            <p class="note fine">Add <bdi>{shown}</bdi> to</p>
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <ul onkeydown={roving}>
              {#each viewer.own as s (s.id)}
                {@const inIt = viewer.has(s)}
                {@const live = viewer.live.has(s.id)}
                {@const block = s.kind === 'PERSONAL' && !inIt ? personalBlock(approvals) : null}
                {@const as = viewer.namesIn(s).map((n) => clean(n)).join(', ')}
                <li class="row">
                  <button type="button" class="set" aria-disabled={(!inIt && !!block) || viewer.adding !== null}
                    aria-haspopup={inIt ? 'dialog' : undefined}
                    onclick={() => {
                      if (viewer.adding !== null || block) return;
                      if (inIt) return openNamesIn(s.id);
                      void viewer.add(s.id, () => openNamesIn(s.id, name));
                    }}>
                    <span class="set-text">
                      <span class="set-name" title={clean(s.name)}><Name value={s.name} /></span>
                      {#if block}<span class="live fine">{block}</span>{:else if live}<span class="live fine"><Icon name="tv" size={12} />On your channel</span>{/if}
                    </span>
                    {#if viewer.adding === s.id}
                      <span class="state fine">Adding…</span>
                    {:else if inIt}
                      <span class="state fine" title="In this set as {as}">
                        <Icon name="check" size={14} /><span class="as">as <bdi>{as}</bdi></span>
                      </span>
                    {/if}
                  </button>
                  <button
                    type="button"
                    class="alias"
                    aria-label="Names in {clean(s.name)}…"
                    title="Names in {clean(s.name)}…"
                    aria-haspopup="dialog"
                    disabled={!!block || viewer.adding !== null}
                    onclick={() => openNamesIn(s.id)}><Icon name="pencil" size={14} /></button>
                </li>
              {/each}
            </ul>
            {#if viewer.unmarked}<p class="note fine" role="status">Couldn’t check which sets have it already.</p>{/if}
            {#if viewer.addError}
              <p class="note fine err" role="alert">
                {viewer.addError}
              </p>
            {/if}
          {/if}
        </div>
        {#snippet footer()}
          <a class="link fine" href={setsHref(session.me?.id)}>Manage your sets</a>
        {/snippet}
      </Popover>
    {/if}
  {/if}

  {#if onedit}
    <button class="btn btn-s edit" type="button" aria-label={variant === 'bar' ? 'Edit emote' : undefined} onclick={onedit}><Icon name="pencil" /><span class="word">Edit emote</span></button>
  {/if}

  {#if canDownload && picture}<EmoteDownload emote={{ ...picture, name }} {variant} />{/if}
  <span class="sr-only" role="status">{said}</span>
  <Popover label="More actions" bind:open={moreOpen} align="end" width={moreWidth} sheet onclose={() => (mode = 'menu')}>
    {#snippet trigger(props)}
      <button class="btn btn-s more" type="button" aria-label={variant === 'bar' ? 'More actions' : undefined} {...props}>
        <span class="word">More</span><Icon name={variant === 'bar' ? 'more' : 'chevron-down'} size={variant === 'bar' ? 18 : 16} />
      </button>
    {/snippet}
    {#if mode === 'menu'}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="menu" onkeydown={roving}>
        <li>
          <button type="button" class="item" onclick={() => linkCopy.copy(link())}>
            <SwapIcon a="link" b="check" on={linkCopy.copied} />{linkCopy.copied ? 'Link copied' : linkCopy.failed ? 'Couldn’t copy' : 'Copy link'}
          </button>
        </li>
        {#if canDownload && picture}
          <li>
            <button type="button" class="item" onclick={() => (mode = 'links')}>
              <Icon name="image" /><span class="lbl">Copy image link</span><Icon name="chevron-right" size={14} />
            </button>
          </li>
        {/if}
        {#if signedIn}
          <li>
            {#if hidden}
              <button type="button" class="item" onclick={() => run(() => personal.unhideEmote(emoteId), `${shown} is visible again.`)}><Icon name="eye" />Show for me</button>
            {:else}
              <button type="button" class="item" onclick={() => run(() => personal.hideEmote(emoteId), `Hid ${shown}. Undo it here or in Settings.`)}><Icon name="eye-off" />Hide for me</button>
            {/if}
          </li>
          {#if canHideCreator && owner}
            <li>
              {#if creatorHidden}
                <button type="button" class="item" onclick={() => run(() => personal.unhideCreator(owner.id), `${creatorName}’s emotes are visible again.`)}>
                  <Icon name="user-plus" /><span class="lbl">Show everything by <bdi>{creatorName}</bdi></span>
                </button>
              {:else}
                <button type="button" class="item" onclick={() => run(() => personal.hideCreator(owner.id), `Hid all emotes by ${creatorName}.`)}>
                  <Icon name="user-x" /><span class="lbl">Hide everything by <bdi>{creatorName}</bdi></span>
                </button>
              {/if}
            </li>
          {/if}
        {/if}
        {#if reportable}
          <li><button type="button" class="item" onclick={() => (mode = 'report')}><Icon name="flag" />Report</button></li>
        {/if}
        {#if canMerge}
          <li><button type="button" class="item" onclick={openMerge}><Icon name="arrow-right" /><span class="lbl">Merge into another emote</span></button></li>
        {/if}
        {#if deletable}
          <li>
            <Confirm label="Delete emote" confirm="Click again to delete" busy={deleting} onconfirm={remove}>
              {#snippet trigger(props)}
                <button type="button" class="item danger" aria-disabled={deleting} {...props}>
                  <Icon name="trash" />{deleting ? 'Deleting…' : 'Delete emote'}
                </button>
              {/snippet}
            </Confirm>
          </li>
        {/if}
      </ul>
    {:else if mode === 'links' && picture}
      <EmoteLinks emote={picture} onback={() => (mode = 'menu')} />
    {:else}
      <ReportForm {viewer} {name} oncancel={() => (moreOpen = false)} />
    {/if}
  </Popover>
  {#if canMerge}<MergeEmoteDialog bind:this={mergeDialog} {emoteId} {name} />{/if}
</div>

<style>
  p { margin: 0; }
  .actions-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 8px; }
  .btn :global(.icon) { flex: none; }
  .btn { gap: 8px; }
  .more { gap: 6px; padding-right: 10px; }
  .lbl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .more :global(.icon) { color: var(--muted); }

  .bar { flex-wrap: nowrap; justify-content: stretch; }
  .bar > :global(.pop-root:first-child), .bar > .add { flex: 1; min-width: 0; }
  .bar .add { width: 100%; height: 44px; }
  .bar .edit, .bar .more { width: 44px; height: 44px; padding: 0; justify-content: center; }
  .bar .word { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .bar .more :global(.icon) { color: inherit; }

  .sets { display: grid; gap: 2px; grid-template-columns: minmax(0, 1fr); }
  .note { padding: 6px 8px; }
  .err { color: var(--text); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; grid-template-columns: minmax(0, 1fr); }
  .set, .item, .back { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 40px; padding: 0 10px;
    border: 0; border-radius: var(--radius-btn); background: none; color: var(--text); font: inherit; font-size: var(--t-ui);
    text-align: left; cursor: pointer; transition: background-color var(--fast), transform var(--dur-press) ease-out;
    touch-action: manipulation; user-select: none; -webkit-user-select: none; }
  .set { min-height: 44px; padding-block: 4px; }
  /* The More menu's rows: compact, like every cyex menu (28px rows; 44px on touch). */
  .item { min-height: 28px; gap: 8px; padding: 0 8px; border-radius: var(--radius); font-size: var(--t-fine); }
  .item :global(svg) { width: 14px; height: 14px; }
  :global(html[data-input='touch']) .item { min-height: 44px; font-size: var(--t-ui); }
  .item :global(.icon) { color: var(--muted); }
  .item :global(.swap) { color: var(--muted); }
  .item.danger, .item.danger :global(.icon) { color: var(--red); }
  .back { gap: 6px; margin-bottom: 4px; padding-left: 4px; font-weight: 600; }
  .back :global(.icon) { color: var(--muted); }
  .set:active:not([aria-disabled='true']), .item:active, .back:active { transform: scale(var(--press)); }
  .set[aria-disabled='true'] { cursor: default; }
  .set-text { flex: 1; min-width: 0; display: grid; }
  .set-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .live { display: inline-flex; align-items: center; gap: 4px; color: var(--muted); }
  .live :global(.icon) { color: var(--accent-text); }
  .set[aria-disabled='true'] .set-name { color: var(--muted); }
  .state { display: inline-flex; align-items: center; gap: 4px; flex: none; max-width: 50%; min-width: 0; }
  .state .as { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row { display: flex; align-items: stretch; gap: 2px; }
  .row .set { flex: 1; min-width: 0; }
  .alias { flex: none; width: 36px; display: grid; place-items: center; border: 0; border-radius: var(--radius-btn); background: none;
    color: var(--muted); cursor: pointer; transition: background-color var(--fast), color var(--fast); touch-action: manipulation; }
  .alias:disabled { opacity: .5; cursor: default; }
  .alias:focus-visible { outline-offset: -2px; }
  :global(html[data-input='touch']) .alias { width: 44px; }
  @media (hover: hover) { .alias:not(:disabled):hover { background: var(--surface-2); color: var(--text); } }
  .set:focus-visible, .item:focus-visible, .back:focus-visible { outline-offset: -2px; }
  @media (hover: hover) {
    .set:hover:not([aria-disabled='true']), .item:hover, .back:hover { background: var(--surface-2); }
  }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .set, :global(html:not([data-motion='full'])) .item, :global(html:not([data-motion='full'])) .back { transition: background-color var(--fast); } }
</style>
