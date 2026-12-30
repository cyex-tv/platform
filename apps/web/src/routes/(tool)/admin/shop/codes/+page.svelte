<script lang="ts">
  // Admin: redeem codes (codes.manage or a finer code permission, ADR 0016, 0047 and 0059), a dense table; the
  // picked batch (?batch=<id>) opens in the inspector with its facts, its codes (each can be revoked on its own;
  // with codes.reveal, codes kept encrypted can be shown in full, audited) and who redeemed them, and Disable /
  // Enable; a disabled batch can be deleted for good with codes.delete. New batch opens the creator (CodeCreator.svelte): one custom code, or 1 to 1.000 generated ones, each
  // one string of 6 to 12 characters. Making a batch shows the plain codes once, with Copy all and Download .txt /
  // .csv. Arrows move over the rows, Enter picks, Escape closes the inspector.
  import { tick } from 'svelte';
  import { page as route } from '$app/state';
  import { gql } from '$lib/api';
  import { batchState, batchUsage, codesCsv, daysKind, givesText, isUnlimited, noRenew, redeemLink } from '$lib/admin/shop-codes';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys, pickInUrl } from '$lib/admin/ui/pick';
  import { copy } from '$lib/clipboard.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, count, date, dateTime, iso } from '$lib/format';
  import type { CodeBatchFieldsFragment, CodeRedemptionsQuery, RedeemCodesQuery } from '$lib/gql/graphql';
  import {
    ADMIN_EVENTS,
    CODE_BATCHES,
    CODE_REDEMPTIONS,
    CREATE_CODE_BATCH,
    DELETE_CODE_BATCH,
    DISABLE_CODE_BATCH,
    ENABLE_CODE_BATCH,
    REDEEM_CODES,
    REVEAL_REDEEM_CODES,
    SET_REDEEM_CODE_DISABLED,
    SHOP_ITEMS,
  } from '$lib/queries';
  import CodesDialog from '$lib/shop/CodesDialog.svelte';
  import { CODE_PERMISSIONS, ITEM_PERMISSIONS } from '$lib/admin/permissions';
  import Gate from '$lib/shop/Gate.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { loadShopCounts } from '$lib/shop/counts.svelte';
  import { staffMessage } from '$lib/shop/shop';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { appendUnique, pageToken } from '$lib/tool/paging';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import CodeCreator from './CodeCreator.svelte';

  type Batch = CodeBatchFieldsFragment;
  const PER = 25;
  let more = $state<Batch[]>([]);
  let page = $state(1);
  let loadingMore = $state(false);
  let busy = $state(false);

  const token = pageToken();
  const L = loader(async ({ fetch }) => {
    token.reset();
    more = [];
    page = 1;
    loadingMore = false;
    const [batches, items, catalog, events] = await Promise.all([
      gql(CODE_BATCHES, { page: 1, perPage: PER }, fetch),
      canItems() ? gql(SHOP_ITEMS, { all: true }, fetch) : null,
      loadCatalog({ unreleased: true }),
      // Event choices need events.manage or events.grant; without either a batch gives no event set.
      canAny('events.manage', 'events.view', 'events.edit', 'events.grant') ? gql(ADMIN_EVENTS, { state: null }, fetch).then((r) => r.events.filter((e) => e.state !== 'ENDED')).catch(() => []) : [],
    ]);
    return { ...batches.codeBatches, shopItems: items?.shopItems ?? [], catalog, events: events.map((e) => ({ id: e.id, title: e.title })) };
  });
  // Item choices need shop.manage; without it the batch just gives picked cosmetics.
  const canItems = () => canAny(...ITEM_PERMISSIONS);
  const mayCreate = $derived(canAny('codes.manage', 'codes.create'));
  const mayDisable = $derived(canAny('codes.manage', 'codes.disable'));
  const mayDelete = $derived(can('codes.delete'));

  const pickedBatch = $derived(L.data ? appendUnique(L.data.items, more).find((b) => b.id === pickedId) ?? null : null);

  async function next() {
    if (loadingMore) return;
    const live = token.begin();
    loadingMore = true;
    try {
      const r = (await gql(CODE_BATCHES, { page: page + 1, perPage: PER })).codeBatches;
      if (!live()) return; // the list was reloaded while this loaded
      page += 1;
      more = appendUnique(more, r.items);
    } catch (e) {
      if (live()) fail(e);
    } finally {
      if (live()) loadingMore = false;
    }
  }

  function replace(r: Batch) {
    L.set(L.data ? { ...L.data, items: L.data.items.map((x) => (x.id === r.id ? r : x)) } : null);
    more = more.map((x) => (x.id === r.id ? r : x));
  }

  // The creator (CodeCreator.svelte), and the one view of the plain codes it made.
  let creator = $state<CodeCreator>();
  let codesDialog: CodesDialog;
  function make(d: { shopItems: { id: string; name: string }[]; catalog: Catalog; events: { id: string; title: string }[] }) {
    // The event's Grant tab links here with ?event=<id>.
    void creator?.open(d, route.url.searchParams.get('event'));
  }
  async function create(input: Record<string, unknown>) {
    let r;
    try {
      r = (await gql(CREATE_CODE_BATCH, { input: input as never })).createCodeBatch;
    } catch (err) {
      throw new Error(staffMessage(err));
    }
    codesDialog.show(r.batch.name, r.codes, r.batch.id ? codesCsv(r.batch, r.codes) : null, Boolean(r.batch.custom), Boolean(r.revealable));
    await L.reload();
    loadShopCounts();
  }

  // Arriving from an event's Grant tab (?event=<id>) opens the creator with that event picked.
  let opened = false;
  $effect(() => {
    if (opened || !L.data || !creator || !route.url.searchParams.get('event')) return;
    opened = true;
    make(L.data);
  });

  async function setDisabled(b: Batch, off: boolean) {
    busy = true;
    try {
      const r = off ? (await gql(DISABLE_CODE_BATCH, { id: b.id })).disableCodeBatch : (await gql(ENABLE_CODE_BATCH, { id: b.id })).enableCodeBatch;
      replace(r);
      notify(`${iso(b.name)} ${off ? 'disabled' : 'enabled'}.`);
    } catch (e) {
      notify(staffMessage(e), true);
    } finally {
      busy = false;
    }
  }

  // A disabled batch can go for good (codes.delete, ADR 0107): its codes and its list of redemptions.
  async function remove(b: Batch) {
    busy = true;
    try {
      await gql(DELETE_CODE_BATCH, { id: b.id });
      unpick();
      notify(`${iso(b.name)} deleted.`);
      await L.reload();
      loadShopCounts();
    } catch (e) {
      notify(staffMessage(e), true);
    } finally {
      busy = false;
    }
  }

  // The picked batch's codes and redemptions, loaded when it opens.
  type Codes = RedeemCodesQuery['redeemCodes'];
  type Uses = CodeRedemptionsQuery['codeRedemptions'];
  let detail = $state<{ id: string; codes: Codes | null; uses: Uses | null; error: string | null } | null>(null);
  // Codes shown in full (codes.reveal, ADR 0059), by code ID, for the batch in `detail`.
  let revealed = $state<{ id: string; codes: Map<string, string> } | null>(null);
  let revealing = $state<string | null>(null);
  const mayReveal = $derived(can('codes.reveal'));
  /** Shows every code of the batch: page by page (100 each, up to 1.000), each page audited by the API. */
  async function revealCodes(batchId: string) {
    if (revealing) return;
    revealing = 'Showing…';
    try {
      const codes = new Map<string, string>();
      let seen = 0;
      for (let page = 1; page <= 10; page++) {
        const r = (await gql(REVEAL_REDEEM_CODES, { batchId, page, perPage: 100 })).revealRedeemCodes;
        for (const c of r.items) if (c.code) codes.set(c.id, c.code);
        seen += r.items.length;
        if (!r.items.length || seen >= r.total || detail?.id !== batchId) break;
        revealing = `Showing… ${count(seen)} of ${count(r.total)}`;
      }
      if (detail?.id === batchId) revealed = { id: batchId, codes };
      notify(codes.size ? `${count(codes.size)} ${codes.size === 1 ? 'code' : 'codes'} shown.` : 'None of these codes were kept, so none can be shown.', !codes.size);
    } catch (e) {
      notify(staffMessage(e), true);
    } finally {
      revealing = null;
    }
  }
  async function copyShown(codes: string[]) {
    notify((await copy(codes.join('\n'))) ? `${count(codes.length)} ${codes.length === 1 ? 'code' : 'codes'} copied.` : 'Couldn’t copy. Select the codes instead.', false);
  }
  let tab = $state<'codes' | 'uses'>('codes');
  $effect(() => {
    const id = pickedId;
    if (!id) {
      detail = null;
      return;
    }
    if (detail?.id === id) return;
    detail = { id, codes: null, uses: null, error: null };
    revealed = null;
    void Promise.all([gql(REDEEM_CODES, { batchId: id, page: 1, perPage: 100 }), gql(CODE_REDEMPTIONS, { batchId: id, page: 1, perPage: 100 })])
      .then(([c, u]) => {
        if (detail?.id === id) detail = { id, codes: c.redeemCodes, uses: u.codeRedemptions, error: null };
      })
      .catch((e) => {
        if (detail?.id === id) detail = { id, codes: null, uses: null, error: staffMessage(e) };
      });
  });

  let codeBusy = $state<string | null>(null);
  async function revoke(id: string, off: boolean) {
    if (!detail?.codes) return;
    codeBusy = id;
    try {
      const r = (await gql(SET_REDEEM_CODE_DISABLED, { id, disabled: off })).setRedeemCodeDisabled;
      if (detail?.codes) detail.codes = { ...detail.codes, items: detail.codes.items.map((c) => (c.id === r.id ? r : c)) };
      notify(off ? `Code ${r.hint} revoked.` : `Code ${r.hint} works again.`);
    } catch (e) {
      notify(staffMessage(e), true);
    } finally {
      codeBusy = null;
    }
  }

  async function copyCode(text: string, link = false) {
    notify((await copy(link ? redeemLink(text) : text)) ? (link ? 'Link copied.' : 'Code copied.') : 'Couldn’t copy. Select the code instead.', false);
  }

  const pickedId = $derived(route.url.searchParams.get('batch'));
  let body = $state<HTMLElement>();
  function pick(id: string | null) {
    void pickInUrl('batch', id);
  }
  // Closing the inspector puts focus back on the batch's row.
  function unpick() {
    const id = pickedId;
    pick(null);
    void tick().then(() => body?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? '')}"]`)?.focus());
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !pickedId || e.defaultPrevented || document.querySelector('dialog[open]')) return;
    if ((e.target as HTMLElement | null)?.closest('input, textarea, select')) return;
    e.preventDefault();
    unpick();
  }
  function rowKey(e: KeyboardEvent, id: string) {
    if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
      e.preventDefault();
      pick(id);
    }
  }
  const gives = (b: Batch) => givesText({ ...b, itemName: b.itemName ? clean(b.itemName) : null });
  const codeLabel = (b: Batch) => (b.custom ? (b.customCode ?? '') : `${b.prefix}XXXX…`);
</script>

<svelte:head><title>{pickedBatch ? `${clean(pickedBatch.name)} - Codes` : 'Codes'} - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} />

<Gate permission="codes.manage" any={CODE_PERMISSIONS.slice(1)}>
  <Split label="Code batch" open={!!pickedBatch} onclose={() => pick(null)}>
    <Bar title="Codes" count={L.data ? `${count(L.data.total)} ${L.data.total === 1 ? 'batch' : 'batches'}` : null}>
      {#snippet actions()}
        {#if mayCreate}<button class="ui-btn primary small" type="button" disabled={!L.data} onclick={() => L.data && make(L.data)}><Icon name="plus" size={15} />New batch</button>{/if}
      {/snippet}
    </Bar>

    <LoadGate source={L} label="Loading batches…">
      {#snippet children(d)}
        {@const rows = appendUnique(d.items, more)}
        {#if !rows.length}
          <State title="No batches yet.">
            Create one code or a batch for giveaways by choosing the rewards and how many codes.
            {#snippet actions()}{#if mayCreate}<button class="ui-btn primary" type="button" onclick={() => make(d)}>New batch</button>{/if}{/snippet}
          </State>
        {:else}
          <table class="adm-table stack">
            <thead>
              <tr><th>Batch</th><th class="num" style="width:64px">Codes</th><th class="num" style="width:140px">Used</th><th style="width:100px">Status</th><th style="width:100px">Expires</th></tr>
            </thead>
            <tbody bind:this={body} use:gridKeys={'tr[data-item]'}>
              {#each rows as b, n (b.id)}
                {@const st = batchState(b)}
                {@const u = batchUsage(b)}
                <tr data-row data-item={b.id} aria-current={b.id === pickedId ? 'true' : undefined} tabindex={(pickedBatch ? b.id === pickedId : n === 0) ? 0 : -1}
                  onclick={() => pick(b.id)} onkeydown={(e) => rowKey(e, b.id)}>
                  <td class="ell pk"><span class="txt"><span class="nm"><bdi>{clean(b.name)}</bdi><span class="pre">{codeLabel(b)}</span>{#if daysKind(b)}<span class="tag kind">{daysKind(b)}</span>{/if}{#if noRenew(b)}<span class="tag kind">No auto-renew</span>{/if}</span><span class="sub"><bdi>{gives(b)}</bdi></span></span></td>
                  <td class="num" data-l="Codes">{count(b.codeCount)}</td>
                  <td class="num" data-l="Used">{count(u.used)}{u.unlimited ? '' : ` of ${count(u.total)}`}{#if b.pending}{' '}<span class="dim">+{count(b.pending)} held</span>{/if}</td>
                  <td data-l="State"><span class="adm-flags"><span class:ok={st === 'Active'}>{st}</span></span></td>
                  <td class="dim mono" data-l="Expires">{b.expiresAt ? date(b.expiresAt) : 'Never'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          {#if rows.length < d.total}
            <div class="adm-pager">
              <button class="ui-btn secondary small" type="button" disabled={loadingMore} onclick={next}>{loadingMore ? 'Loading…' : 'Show more'}</button>
              <span>{count(rows.length)} of {count(d.total)}</span>
            </div>
          {/if}
        {/if}
      {/snippet}
    </LoadGate>

    {#snippet empty()}
      <div class="adm-ip-head"><span class="adm-label">Batch</span></div>
      <p class="none">Select a batch to see its codes and redemptions, revoke a code, or disable and delete it.</p>
    {/snippet}

    {#snippet panel()}
      {#if pickedBatch}
        {@const b = pickedBatch}
        {@const st = batchState(b)}
        {@const u = batchUsage(b)}
        <div class="adm-ip-head">
          <span class="adm-label">Batch</span>
          <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={unpick} />
        </div>
        <div class="adm-ip-body">
          <section class="adm-sec">
            <h2 class="adm-name"><bdi>{clean(b.name)}</bdi></h2>
            <p class="adm-flags"><span class:ok={st === 'Active'}>{st}</span>{#if daysKind(b)}<span>{daysKind(b)}</span>{/if}{#if noRenew(b)}<span>No auto-renew</span>{/if}<span class="adm-num">{codeLabel(b)}</span></p>
            {#if b.custom && b.customCode}
              <div class="own"><code>{b.customCode}</code><button class="ui-btn secondary small" type="button" onclick={() => copyCode(b.customCode ?? '')}><Icon name="copy" size={14} />Copy</button><button class="ui-btn secondary small" type="button" onclick={() => copyCode(b.customCode ?? '', true)}><Icon name="link" size={14} />Copy link</button></div>
            {/if}
            {#if b.note}<p class="note-text"><bdi>{clean(b.note)}</bdi></p>{/if}
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Usage</h3>
            <dl class="adm-kv">
              <dt>Codes</dt><dd>{count(b.codeCount)}{#if b.disabledCodes}<span class="dim"> ({count(b.disabledCodes)} revoked)</span>{/if}</dd>
              <dt>Uses per code</dt><dd>{isUnlimited(b.usesPerCode) ? 'Unlimited' : count(b.usesPerCode)}</dd>
              <dt>Total limit</dt><dd>{b.maxUses != null ? count(b.maxUses) : 'None'}</dd>
              <dt>Per account</dt><dd>{b.codeCount === 1 ? 'Once' : b.perAccountLimit != null ? `${count(b.perAccountLimit)} ${b.perAccountLimit === 1 ? 'code' : 'codes'}` : 'No limit'}</dd>
              <dt>Used</dt><dd>{count(u.used)}{u.unlimited ? '' : ` of ${count(u.total)}`}</dd>
              {#if b.pending}<dt>Held</dt><dd>{count(b.pending)}</dd>{/if}
              <dt>Unused</dt><dd>{u.unlimited ? 'Unlimited' : count(u.left)}</dd>
            </dl>
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Details</h3>
            <dl class="adm-kv">
              <dt>Grants</dt><dd class="txt">{gives(b)}</dd>
              {#if daysKind(b)}<dt>Redeeming</dt><dd class="txt">{daysKind(b) === 'Free trial' ? 'Free trial: opens a 0$ checkout' : 'No checkout: days given at once'}</dd>{#if daysKind(b) === 'Free trial'}<dt>Renewal</dt><dd class="txt">{noRenew(b) ? 'No auto-renew after the trial' : 'Renews after the trial'}</dd>{/if}{/if}
              <dt>Starts</dt><dd class="mono">{b.startsAt ? dateTime(b.startsAt) : 'When made'}</dd>
              <dt>Expires</dt><dd class="mono">{b.expiresAt ? dateTime(b.expiresAt) : 'Never'}</dd>
              {#if !b.custom}<dt>Length</dt><dd>{count(b.codeLength)} characters</dd>{/if}
              {#if b.disabledAt}<dt>Disabled</dt><dd class="mono">{dateTime(b.disabledAt)}</dd>{/if}
              <dt>Created</dt><dd class="mono">{dateTime(b.createdAt)}</dd>
              {#if b.createdBy}<dt>Created by</dt><dd class="txt"><bdi>{clean(b.createdBy.displayName)}</bdi></dd>{/if}
              <dt>ID</dt><dd class="mono">{b.id}</dd>
            </dl>
          </section>
          {#if mayDisable || (mayDelete && b.disabledAt)}
          <section class="adm-sec">
            <div class="adm-acts row">
              {#if !mayDisable}<!-- Only deleting. -->{:else if b.disabledAt}
                <button class="ui-btn secondary small" type="button" disabled={busy} onclick={() => setDisabled(b, false)}>Enable</button>
              {:else}
                <Confirm small label="Disable" confirm="Click again to disable all codes" {busy} onconfirm={() => setDisabled(b, true)} />
              {/if}
              {#if mayDelete && b.disabledAt}<Confirm small label="Delete" confirm="Click again to delete for good" {busy} onconfirm={() => remove(b)} />{/if}
            </div>
            {#if mayDelete && b.disabledAt}<p class="hint">Deleting removes the codes and the list of who used them, and closes checkouts still open for them. What people already got stays theirs.</p>{/if}
          </section>
          {/if}
          <section class="adm-sec">
            <Segmented label="Show" size="s" options={[{ value: 'codes', label: 'Codes' }, { value: 'uses', label: 'Redemptions' }]} value={tab} onchange={(v) => (tab = v)} />
            {#if !detail || (!detail.codes && !detail.error)}
              <p class="none" aria-busy="true">Loading…</p>
            {:else if detail.error}
              <p class="problem" role="alert">{detail.error}</p>
            {:else if tab === 'codes' && detail.codes}
              {@const shown = revealed?.id === b.id ? revealed.codes : null}
              {@const kept = detail.codes.items.some((c) => c.revealable)}
              {#if mayReveal && kept}
                <div class="reveal">
                  {#if shown}
                    <button class="ui-btn secondary small" type="button" onclick={() => copyShown([...shown.values()])} disabled={!shown.size}><Icon name="copy" size={14} />{shown.size > detail.codes.items.length ? `Copy all ${count(shown.size)} codes` : 'Copy shown codes'}</button>
                    <button class="ui-btn secondary small" type="button" onclick={() => (revealed = null)}><Icon name="eye-off" size={14} />Hide</button>
                  {:else}
                    <button class="ui-btn secondary small" type="button" disabled={Boolean(revealing)} onclick={() => revealCodes(b.id)}><Icon name="eye" size={14} />{revealing ?? (detail.codes.total > 100 ? `Show all ${count(detail.codes.total)} codes` : 'Show codes')}</button>
                    <span class="dim">Recorded in the audit log.</span>
                  {/if}
                </div>
              {/if}
              <ul class="list" aria-label="Codes">
                {#each detail.codes.items as c (c.id)}
                  {@const full = shown?.get(c.id)}
                  <li class:off={c.disabledAt}>
                    {#if full}<code class="full">{full}</code><IconButton label="Copy {full}" icon="copy" size="s" onclick={() => copyCode(full)} /><IconButton label="Copy link to {full}" icon="link" size="s" onclick={() => copyCode(full, true)} />{:else}<code>{c.hint}</code>{/if}
                    <span class="dim">{count(c.uses)}{isUnlimited(b.usesPerCode) ? '' : ` of ${count(b.usesPerCode)}`}{c.pending ? ` · ${count(c.pending)} held` : ''}</span>
                    {#if !mayDisable}
                      {#if c.disabledAt}<span class="dim">Revoked</span>{/if}
                    {:else if c.disabledAt}
                      <button class="ui-btn secondary small" type="button" disabled={codeBusy === c.id} onclick={() => revoke(c.id, false)}>Restore</button>
                    {:else}
                      <Confirm small label="Revoke" name={c.hint} confirm="Click again to revoke" busy={codeBusy === c.id} onconfirm={() => revoke(c.id, true)} />
                    {/if}
                  </li>
                {/each}
              </ul>
              {#if detail.codes.total > detail.codes.items.length}<p class="none">First {count(detail.codes.items.length)} of {count(detail.codes.total)} codes.</p>{/if}
              {#if !b.custom}<p class="hint">{kept ? (mayReveal ? 'Codes are kept encrypted: Show codes shows them in full.' : 'Codes show only their last characters. Staff with Reveal codes can show them in full.') : 'Generated codes made before they were kept encrypted show only their last characters.'}</p>{/if}
            {:else if detail.uses}
              {#if !detail.uses.items.length}
                <p class="none">Nobody has used these codes yet.</p>
              {:else}
                <ul class="list" aria-label="Redemptions">
                  {#each detail.uses.items as r (r.codeId + (r.account?.id ?? ''))}
                    <li>
                      <span class="who"><bdi>{r.account ? clean(r.account.displayName) || r.account.id : 'Deleted account'}</bdi></span>
                      <code>{r.codeHint}</code>
                      <span class="dim mono">{r.status === 'PENDING' ? `Held until ${dateTime(r.heldUntil ?? r.redeemedAt)}, not used` : dateTime(r.completedAt ?? r.redeemedAt)}</span>
                    </li>
                  {/each}
                </ul>
                {#if detail.uses.total > detail.uses.items.length}<p class="none">Latest {count(detail.uses.items.length)} of {count(detail.uses.total)}.</p>{/if}
              {/if}
            {/if}
          </section>
        </div>
      {/if}
    {/snippet}
  </Split>

  <CodeCreator bind:this={creator} canSkip={can('subscriptions.grant')} oncreate={create} />

  <CodesDialog bind:this={codesDialog} />
</Gate>

<style>
  .stack { table-layout: fixed; }
  tr[aria-current='true'] .pk { font-weight: 700; }
  .txt { display: grid; line-height: 1.25; }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  .none, .hint { margin: 0; padding: 8px 0; font-size: var(--t-small); color: var(--dim); }
  .adm-ip-head + .none { padding: 16px; }
  .pre { margin-left: 6px; font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); }
  .tag { margin-left: 6px; font-size: var(--t-fine); font-weight: 600; color: var(--accent-text); }
  .tag.kind { color: var(--muted); }
  .pk { font-weight: 600; }
  .dim { color: var(--dim); }
  .mono { font-family: var(--font-mono); }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .own { display: flex; align-items: center; gap: 8px; margin-top: 8px; }
  .own code { flex: 1; min-width: 0; padding: 6px 8px; border: 1px solid var(--border); border-radius: var(--radius); font-family: var(--font-mono); font-size: var(--t-ui); overflow-wrap: anywhere; }
  .note-text { margin: 8px 0 0; font-size: var(--t-small); color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
  .list { list-style: none; margin: 8px 0 0; padding: 0; display: grid; border-top: 1px solid var(--border); }
  .list li { display: flex; align-items: center; gap: 10px; min-height: 40px; border-bottom: 1px solid var(--border); font-size: var(--t-small); min-width: 0; }
  .list li code { font-family: var(--font-mono); flex: none; }
  .list li .dim { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list li.off code { text-decoration: line-through; color: var(--dim); }
  .list li code.full { font-weight: 600; letter-spacing: .04em; }
  .reveal { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 8px; font-size: var(--t-fine); }
  .who { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
</style>
