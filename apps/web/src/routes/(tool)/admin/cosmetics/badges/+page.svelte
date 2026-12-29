<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  // Every badge as a tile (picture, name, how many own it) with an inspector on the right for the
  // picked one (?badge=<id>): its sizes, tooltip and id, its owners (Give, Revoke) and Edit,
  // Make larger sizes, Delete. New badge / Edit share one dialog (name, tooltip, name on cyex.tv (ADR 0109), subscribers only
  // (ADR 0047), picture upload that waits until its files are made). A badge made before the 128, 256 and 512 px sizes
  // offers Make larger sizes (its files made again from the stored original). Keyboard: arrows
  // move over the tiles, Enter opens one in the inspector, Escape closes it.
  import { page } from '$app/state';
  import { tick } from 'svelte';
  import { fetchWith, gql } from '$lib/api';
  import IconButton from '$lib/components/IconButton.svelte';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys, pickInUrl } from '$lib/admin/ui/pick';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import { forgetCatalog, loadCatalog, loadSiteNames, type Badge } from '$lib/cosmetics/store.svelte';
  import { clean, count, iso } from '$lib/format';
  import { loadGiven, type Given } from '$lib/admin/subscribers/given';
  import { givenLine, stepHref } from '$lib/admin/subscriber-rewards';
  import { COSMETIC_COUNTS, COSMETIC_IMAGE, CREATE_BADGE, DELETE_BADGE, REMAKE_COSMETIC_IMAGE, SET_BADGE_SITE_NAME, UPDATE_BADGE } from '$lib/queries';
  import BadgeOriginal from '$lib/cosmetics/BadgeOriginal.svelte';
  import { badgeOriginal, lacksLadder, lacksOriginal } from '$lib/cosmetics/badgeFile';
  import { badgeMatches, badgeName, givenSiteName, shortBadgeName } from '$lib/cosmetics/site-name.svelte';
  import { waitReady } from '$lib/cosmetics/upload';
  import GrantDialog from '$lib/admin/GrantDialog.svelte';
  import ImageUpload from '$lib/admin/ImageUpload.svelte';
  import Owners from '$lib/admin/Owners.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can } from '$lib/tool/session.svelte';

  const manage = $derived(canAny('cosmetics.manage', 'cosmetics.badges'));
  const mayDelete = $derived(canAny('cosmetics.manage', 'cosmetics.delete'));
  const grant = $derived(can('cosmetics.grant'));

  // Given to subscribers by a reward step (ADR 0050): one read-only line, for staff who see the Subscribers page.
  const seesRewards = can('cosmetics.subscriber_rewards') || can('cosmetics.subscriber_run');
  let given = $state(new Map<string, Given>());
  $effect(() => {
    if (seesRewards) void loadGiven().then((m) => (given = m));
  });

  const L = loader(async () => {
    forgetCatalog();
    const [cat] = await Promise.all([loadCatalog({ unreleased: true }), loadSiteNames(true)]);
    return [...cat.badges.values()];
  });

  // How many own each badge, accounts with all cosmetics included.
  let owners = $state<Record<string, number>>({});
  async function countOwners(signal?: AbortSignal) {
    const r = await gql(COSMETIC_COUNTS, {}, signal && fetchWith(signal)).catch(() => null);
    if (r?.cosmeticCounts) owners = Object.fromEntries(r.cosmeticCounts.badges.map((c) => [c.id, c.owners]));
  }
  $effect(() => {
    if (!L.data || !grant) return;
    const ctl = new AbortController();
    void countOwners(ctl.signal);
    return () => ctl.abort();
  });

  // The picked badge lives in the address; the filter narrows the tiles by name or tooltip.
  const pickedId = $derived(page.url.searchParams.get('badge'));
  const picked = $derived(L.data?.find((b) => b.id === pickedId) ?? null);
  let query = $state('');
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const all = L.data ?? [];
    return q ? all.filter((b) => badgeMatches(b, q) || b.tooltip.toLowerCase().includes(q)) : all;
  });
  let grid = $state<HTMLElement>();
  function pick(id: string | null) {
    void pickInUrl('badge', id);
  }
  // Closing the inspector puts focus back on the badge's tile.
  function unpick() {
    const id = pickedId;
    pick(null);
    void tick().then(() => grid?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? '')}"]`)?.focus());
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !pickedId || e.defaultPrevented || document.querySelector('dialog[open]')) return;
    if ((e.target as HTMLElement | null)?.closest('input, textarea, select')) return;
    e.preventDefault();
    unpick();
  }
  let giving = $state<Badge | null>(null);
  let grantDlg = $state<GrantDialog>();
  let ownerList = $state<Owners>();
  let busy = $state(false);

  // The badge dialog: new (editing null) or edit.
  let dialog: Dialog;
  let editing = $state<Badge | null>(null);
  let name = $state('');
  let tooltip = $state('');
  // What our own pages call it (ADR 0109); empty: its name without the "cyex.tv".
  let siteName = $state('');
  let imageId = $state('');
  // Only subscribers can show it (ADR 0047): owners keep it either way.
  let subOnly = $state(false);
  // The picture is uploading or its files are being made: saving waits for it.
  let picturing = $state(false);
  // A fresh picture field each time the dialog opens (no picture left over from the last badge).
  let opened = $state(0);
  let tried = $state(false);
  let saving = $state(false);
  // A save the API refused, shown in the dialog itself.
  let problem = $state('');
  const nameError = $derived(tried && !name.trim() ? 'Enter a name (1 to 32 characters).' : null);
  // Optional: left empty, chat shows the badge's name on hover.
  const imageError = $derived(tried && !editing && !imageId && !picturing ? 'Upload a picture.' : null);

  // Changed since it opened: Escape and a click outside ask before discarding.
  const dirty = $derived(name !== (editing?.name ?? '') || tooltip !== (editing?.tooltip ?? '') || siteName !== ((editing && givenSiteName(editing.id)) ?? '') || subOnly !== Boolean(editing?.requiresSubscription) || !!imageId || picturing);

  function edit(b: Badge | null) {
    editing = b;
    name = b?.name ?? '';
    tooltip = b?.tooltip ?? '';
    siteName = (b && givenSiteName(b.id)) ?? '';
    subOnly = Boolean(b?.requiresSubscription);
    imageId = '';
    picturing = false;
    opened += 1;
    tried = false;
    problem = '';
    dialog.open();
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (nameError || imageError) return;
    saving = true;
    problem = '';
    try {
      // Saved while the picture is still on its way: wait for it, then save with it.
      // A picture that then fails says why in its field; nothing is saved without it.
      const waited = picturing;
      while (picturing) await new Promise((r) => setTimeout(r, 200));
      if (!dialog.isOpen() || ((waited || !editing) && !imageId)) return;
      const called = siteName.trim();
      if (editing) {
        await gql(UPDATE_BADGE, { id: editing.id, input: { name: name.trim(), tooltip: tooltip.trim(), imageId: imageId || null, requiresSubscription: subOnly } });
        if (called !== (givenSiteName(editing.id) ?? '')) await gql(SET_BADGE_SITE_NAME, { badgeId: editing.id, siteName: called || null });
        notify(`${iso(name.trim())} saved.`);
      } else {
        const made = (await gql(CREATE_BADGE, { input: { name: name.trim(), tooltip: tooltip.trim(), imageId, requiresSubscription: subOnly } })).createBadge;
        // Made already: when only its name here fails, the dialog goes on as an edit of it.
        editing = made;
        imageId = '';
        if (called) await gql(SET_BADGE_SITE_NAME, { badgeId: made.id, siteName: called });
        notify(`${iso(name.trim())} created.`);
      }
      dialog.close();
      await L.reload();
    } catch (err) {
      problem = err instanceof Error ? err.message : 'Couldn’t save badge. Try again.';
    } finally {
      saving = false;
    }
  }

  // Badges whose files are being made again.
  let remaking = $state<Record<string, boolean>>({});
  const lacksNames = (names: string[]) => lacksLadder(names) || lacksOriginal(names);
  const originalText = (b: Badge) => {
    const o = badgeOriginal(b.image.files);
    return o ? `${o.width} × ${o.height} px` : 'Not generated yet';
  };
  const lacks = (b: Badge) => lacksNames(b.image.files.map((f) => f.name));

  async function remake(b: Badge) {
    remaking[b.id] = true;
    try {
      await gql(REMAKE_COSMETIC_IMAGE, { id: b.image.id });
      // Done when the picture has every size; its old files stay in use meanwhile.
      await waitReady(async () => {
        const img = (await gql(COSMETIC_IMAGE, { id: b.image.id })).cosmeticImage;
        return img && { ...img, ready: img.ready && !lacksNames(img.files.map((f) => f.name)) };
      });
      notify(`Generated all sizes for ${iso(b.name)}.`);
      await L.reload();
    } catch (e) {
      fail(e);
    } finally {
      remaking[b.id] = false;
    }
  }

  async function remove(b: Badge) {
    busy = true;
    try {
      await gql(DELETE_BADGE, { id: b.id });
      notify(`${iso(b.name)} deleted.`);
      if (pickedId === b.id) pick(null);
      await L.reload();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>{picked ? `${clean(picked.name)} - Badges` : 'Badges'} - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} />

<Split label="Badge" open={!!picked} onclose={() => pick(null)}>
  <Bar title="Badges" count={L.data ? `${count(L.data.length)} ${L.data.length === 1 ? 'badge' : 'badges'}` : null}>
    {#snippet actions()}
      {#if manage}<button class="ui-btn primary small" type="button" onclick={() => edit(null)}><Icon name="plus" size={15} />New badge</button>{/if}
    {/snippet}
    {#snippet tools()}
      <label class="adm-find grow">
        <Icon name="search" size={15} />
        <span class="sr-only">Filter badges</span>
        <input class="ui-input" type="search" bind:value={query} placeholder="Filter by name or tooltip…" autocomplete="off" spellcheck="false" maxlength="64" />
      </label>
      {#if L.data && query.trim()}<span class="ui-hint adm-num">{count(shown.length)} of {count(L.data.length)}</span>{/if}
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading badges…">
    {#snippet children(badges)}
      {#if !badges.length}
        <State title="No badges yet.">
          Create a badge with a name, tooltip, and square picture.
          {#snippet actions()}{#if manage}<button class="ui-btn primary" type="button" onclick={() => edit(null)}>New badge</button>{/if}{/snippet}
        </State>
      {:else}
        {#if !shown.length}
          <State title="Nothing matches.">No badges match that name or tooltip.</State>
        {:else}
          <ul class="adm-sheet tiles" style="--cell: 150px" bind:this={grid} use:gridKeys aria-label="Badges">
            {#each shown as b, i (b.id)}
              <li>
                <button class="adm-cell tile" type="button" data-item={b.id} aria-current={b.id === pickedId ? 'true' : undefined}
                  tabindex={(pickedId && shown.some((x) => x.id === pickedId) ? b.id === pickedId : i === 0) ? 0 : -1} onclick={() => pick(b.id)}>
                  <span class="tick"><Icon name="check" size={14} /></span>
                  <span class="pic"><BadgeIcon badge={b} size={36} /></span>
                  <span class="nm" title={clean(b.name)}><bdi>{clean(badgeName(b))}</bdi></span>
                  <span class="sub">
                    {#if grant && owners[b.id] !== undefined}<span class="adm-num">{count(owners[b.id])}</span>{owners[b.id] === 1 ? 'owner' : 'owners'}{/if}
                    {#if manage && lacks(b)}<span class="old" title="Made before the larger sizes">Old sizes</span>{/if}
                    {#if b.requiresSubscription}<span class="subs" title="Only subscribers can show it"><Icon name="lock" size={11} />Subs</span>{/if}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    {/snippet}
  </LoadGate>

  {#snippet empty()}
    <div class="adm-ip-head"><span class="adm-label">Badge</span></div>
    <p class="none">Select a badge to view its sizes and owners, grant it, or edit it.</p>
  {/snippet}

  {#snippet panel()}
    {#if picked}
      {@const b = picked}
      <div class="adm-ip-head">
        <span class="adm-label">Badge</span>
        <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={unpick} />
      </div>
      <div class="adm-ip-body">
        <section class="adm-sec">
          <div class="ladder" aria-label="Sizes">
            {#each [18, 36, 72] as px (px)}<span class="step"><BadgeIcon badge={b} size={px} /><span class="ui-hint ui-num">{px}</span></span>{/each}
          </div>
          {#key b.image.id}
            <div class="orig" aria-label="Original">
              <BadgeOriginal badge={b} />
            </div>
          {/key}
          <h2 class="adm-name"><bdi>{clean(b.name)}</bdi></h2>
          <p class="tip">“<bdi>{clean(b.tooltip)}</bdi>”</p>
        </section>
        <section class="adm-sec">
          <h3 class="adm-label">Details</h3>
          <dl class="adm-kv">
            <dt>On cyex.tv</dt><dd class="txt"><bdi>{clean(badgeName(b))}</bdi></dd>
            {#if grant}<dt>Owners</dt><dd>{owners[b.id] === undefined ? '…' : count(owners[b.id])}</dd>{/if}
            <dt>Original</dt><dd class="txt ui-num">{originalText(b)}</dd>
            <dt>Sizes</dt><dd class="txt">{lacksLadder(b.image.files.map((f) => f.name)) ? 'Up to 72 px' : 'Up to 512 px'}</dd>
            <dt>Shown by</dt><dd class="txt">{b.requiresSubscription ? 'Subscribers only' : 'Every owner'}</dd>
            {#if given.get(`BADGE:${b.id}`)}{@const g = given.get(`BADGE:${b.id}`)!}<dt>Reward</dt><dd class="txt"><a href={stepHref(g.id)}>{givenLine(g.minMonths)}</a></dd>{/if}
            <dt>ID</dt><dd class="mono">{b.id}</dd>
          </dl>
        </section>
        {#if manage || mayDelete}
          <section class="adm-sec">
            <div class="adm-acts row">
              {#if manage}
                <button class="ui-btn secondary small" type="button" onclick={() => edit(b)}><Icon name="pencil" size={14} />Edit</button>
                {#if lacks(b)}
                  <button class="ui-btn secondary small" type="button" disabled={remaking[b.id]} title="Created before larger sizes or the original were stored; generate them from the stored picture." onclick={() => remake(b)}>
                    {#if remaking[b.id]}<span class="ui-spinner" aria-hidden="true"></span>Generating sizes…{:else}<Icon name="refresh" size={14} />Generate larger sizes{/if}
                  </button>
                {/if}
              {/if}
              {#if mayDelete}
                <Confirm small label="Delete" confirm={owners[b.id] ? `Click again: ${count(owners[b.id])} ${owners[b.id] === 1 ? 'owner' : 'owners'}` : 'Click again to delete for everyone'} {busy} onconfirm={() => remove(b)} />
              {/if}
            </div>
          </section>
        {/if}
        {#if grant}
          <section class="adm-sec">
            <div class="sec-head">
              <h3 class="adm-label">Owners</h3>
              <button class="ui-btn secondary small" type="button" onclick={() => { giving = b; grantDlg?.open({ id: b.id, name: b.name }); }}><Icon name="user-plus" size={14} />Grant</button>
            </div>
            {#key b.id}
              <div class="owners"><Owners bind:this={ownerList} kind="BADGE" cosmeticId={b.id} name={clean(b.name)} owners={owners[b.id]} onchange={() => countOwners()} /></div>
            {/key}
          </section>
        {/if}
      </div>
    {/if}
  {/snippet}
</Split>

<GrantDialog bind:this={grantDlg} kind="BADGE" ongranted={() => {
  void countOwners();
  if (pickedId === giving?.id) ownerList?.load(1);
}} />

<Dialog bind:this={dialog} title={editing ? `Edit ${iso(editing.name)}` : 'New badge'} titleId="badge-title" busy={saving} guard={dirty} onsubmit={save}>
  <label class="ui-field">
    <span class="ui-label">Name</span>
    <input class="ui-input" bind:value={name} maxlength="32" aria-invalid={nameError ? 'true' : undefined} aria-describedby={nameError ? 'b-name-err' : undefined} />
    {#if nameError}<span class="ui-error" id="b-name-err">{nameError}</span>{/if}
  </label>
  <label class="ui-field">
    <span class="ui-label">Tooltip <span class="opt">(optional)</span></span>
    <input class="ui-input" bind:value={tooltip} maxlength="64" placeholder={name.trim() ? `Shown on hover in chat. Empty: ${name.trim()}` : 'Shown on hover in chat. Empty: the name'} />
  </label>
  <label class="ui-field">
    <span class="ui-label">Name on cyex.tv <span class="opt">(optional)</span></span>
    <input class="ui-input" bind:value={siteName} maxlength="32" placeholder={name.trim() ? `Only on this website. Empty: ${shortBadgeName(name.trim())}` : 'Only on this website. Empty: the name without “cyex.tv”'} />
  </label>
  <label class="ui-check sub-only">
    <input type="checkbox" bind:checked={subOnly} />
    <span>Subscribers only<small>Anyone can own it; only accounts with a subscription can show it in chat.</small></span>
  </label>
  {#key opened}
    <ImageUpload kind="badge" label="Picture" bind:imageId bind:busy={picturing} current={editing?.image ?? null} />
  {/key}
  {#if imageError}<span class="ui-error" role="alert">{imageError}</span>{/if}
  {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? (picturing ? 'Waiting for picture…' : 'Saving…') : editing ? 'Save' : 'Create badge'}</button>
  {/snippet}
</Dialog>

<style>
  /* The contact sheet (admin.css .adm-sheet): the badge on its own ground, the name, how many own it. */
  .opt { font-weight: 400; text-transform: none; letter-spacing: 0; color: var(--dim); }
  .tile { height: 152px; justify-items: center; text-align: center; }
  /* Long names (Subscriber - 3 Years 9 Months) take two lines instead of running into the next cell. */
  .tile .nm { display: block; max-width: 100%; white-space: normal; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .tile .nm > bdi { overflow: visible; white-space: normal; }
  .tile .sub { justify-content: center; min-height: 18px; }
  .old { color: var(--yellow); }
  .subs { display: inline-flex; align-items: center; gap: 3px; color: var(--accent-text); }
  .sub-only { display: flex; align-items: flex-start; gap: 8px; font-size: var(--t-small); }
  .sub-only input { margin-top: 2px; }
  .sub-only span { display: grid; gap: 2px; }
  .sub-only small { color: var(--dim); font-size: var(--t-fine); }
  .tile:active { opacity: .6; transition: none; }

  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }
  .ladder { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); align-items: end; border: 1px solid var(--border); }
  .ladder .step { min-height: 112px; padding: 14px 8px 8px; align-content: end; box-shadow: -1px 0 0 var(--border); }
  .step { display: grid; justify-items: center; gap: 6px; }
  .orig { display: grid; place-items: center; padding: 12px; border: 1px solid var(--border); border-top: 0; background: var(--elevated-2); overflow: hidden; }
  .tip { margin: 0; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; }
  .sec-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .owners { margin: 0 -16px -12px; border-top: 1px solid var(--border); }
</style>
