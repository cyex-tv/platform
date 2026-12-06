<script lang="ts">
  // Admin: redeem codes (codes.manage or a finer code permission, ADR 0016 and 0047), a dense table; the picked batch
  // (?batch=<id>) opens in the inspector with its facts, its codes (each can be revoked on its own)
  // and who redeemed them, and Disable / Enable.
  // The generator makes one custom code, or 1 to 1.000 codes of 8 to 32 random characters from a
  // readable alphabet (no 0, 1, I, L or O) after an optional prefix. Limits: uses per code, uses
  // over the batch, codes per account; a validity window; a staff note. A code gives any mix of a
  // shop item, events, badges and paints, and days of subscription, and can require a Paddle
  // checkout first (the rewards come when Paddle confirms it). Making a batch shows the plain codes
  // ONCE, with Copy all and Download .txt / .csv: the server keeps only hashes (a custom code stays
  // on its batch). Arrows move over the rows, Enter picks, Escape closes the inspector.
  import { tick } from 'svelte';
  import { page as route } from '$app/state';
  import { gql } from '$lib/api';
  import { BATCH_STEPS, batchState, batchUsage, codeShape, codesCsv, customCode, daysKind, daysProblem, daysText, firstBadStep, FORMAT_FIELDS, formatLine, givesText, LENGTH_MAX, LENGTH_MIN, noRenew, renewalApplies, shownProblems } from '$lib/admin/shop-codes';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys, pickInUrl } from '$lib/admin/ui/pick';
  import { copy } from '$lib/clipboard.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, count, date, dateTime, iso, toLocalInput } from '$lib/format';
  import type { CodeBatchFieldsFragment, CodeRedemptionsQuery, RedeemCodesQuery } from '$lib/gql/graphql';
  import {
    ADMIN_EVENTS,
    CODE_BATCHES,
    CODE_REDEMPTIONS,
    CREATE_CODE_BATCH,
    DISABLE_CODE_BATCH,
    ENABLE_CODE_BATCH,
    REDEEM_CODES,
    SET_REDEEM_CODE_DISABLED,
    SHOP_ITEMS,
  } from '$lib/queries';
  import CosmeticsPick from '$lib/shop/CosmeticsPick.svelte';
  import CodesDialog from '$lib/shop/CodesDialog.svelte';
  import { CODE_PERMISSIONS, ITEM_PERMISSIONS } from '$lib/admin/permissions';
  import Gate from '$lib/shop/Gate.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { loadShopCounts } from '$lib/shop/counts.svelte';
  import { fromLocalInput, parseCount, staffMessage } from '$lib/shop/shop';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { appendUnique, pageToken } from '$lib/tool/paging';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';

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

  // The make-a-batch form.
  let dialog = $state<Dialog>();
  let catalog = $state<Catalog | null>(null);
  let itemChoices = $state<{ id: string; name: string }[]>([]);
  let mode = $state<'generate' | 'custom'>('generate');
  let name = $state('');
  let prefix = $state('');
  let amount = $state('10');
  let length = $state('12');
  let own = $state('');
  let uses = $state('1');
  let maxUses = $state('');
  let perAccount = $state('1');
  let starts = $state('');
  let expires = $state('');
  let note = $state('');
  let itemId = $state('');
  let badgeIds = $state<string[]>([]);
  let paintIds = $state<string[]>([]);
  let eventChoices = $state<{ id: string; title: string }[]>([]);
  let eventIds = $state<string[]>([]);
  let days = $state('');
  let checkout = $state(false);
  let skip = $state(false);
  // Renewing after the trial is what happens today; the switch only shows for free trials.
  let renew = $state(true);
  let priceId = $state('');
  // Two steps (what it grants, then limits and dates); each shows its mistakes once it was tried.
  let step = $state(0);
  let tried = $state<boolean[]>([false, false]);
  // "Code format" is one line until it is opened (or holds a mistake).
  let formatOpen = $state(false);
  // The expiry quick pick last pressed; typing a date by hand clears it.
  let expiryPick = $state('');
  let saving = $state(false);
  let problem = $state<string | null>(null);

  // "1000" or the site's own "1.000"; an empty optional field is null.
  const num = parseCount;
  const opt = (s: string) => (s.trim() ? num(s) : null);
  const custom = $derived(mode === 'custom');
  const inRange = (v: number | null, lo: number, hi: number) => v === null || (v >= lo && v <= hi);
  // The payment step is skipped (days at once, no checkout): only with subscriptions.grant, days, and no Paddle checkout.
  const canSkip = $derived(can('subscriptions.grant'));
  const skipNow = $derived(canSkip && skip && !checkout && !!days.trim());
  const trial = $derived(renewalApplies(!!days.trim(), skipNow, checkout));
  const problems = $derived({
    name: (!name.trim() || name.trim().length > 64) ? 'Enter a name (1 to 64 characters). Visible to staff only.' : null,
    prefix: !custom && !/^[A-Za-z0-9]{0,12}$/.test(prefix.trim()) ? 'Enter up to 12 letters or digits, or leave it empty.' : null,
    own: custom && !customCode(own) ? 'Enter 4 to 32 letters, digits or dashes. No spaces.' : null,
    amount: !custom && !(num(amount) >= 1 && num(amount) <= 1000) ? 'Enter between 1 and 1.000 codes.' : null,
    length: !custom && !(num(length) >= LENGTH_MIN && num(length) <= LENGTH_MAX) ? `Enter ${LENGTH_MIN} to ${LENGTH_MAX} characters.` : null,
    uses: !(num(uses) >= 1 && num(uses) <= 1_000_000) ? 'Enter between 1 and 1.000.000 uses. Each account can redeem a code once.' : null,
    maxUses: (Number.isNaN(opt(maxUses)) || !inRange(opt(maxUses), 1, 1_000_000)) ? 'Enter 1 to 1.000.000, or leave it empty for no total limit.' : null,
    perAccount: (Number.isNaN(opt(perAccount)) || !inRange(opt(perAccount), 1, 1000)) ? 'Enter 1 to 1.000, or leave it empty for no limit.' : null,
    starts: starts && Date.parse(starts) < Date.now() - 60_000 ? 'Choose a time from now on, or leave it empty to start now.' : null,
    expires:
      expires && (Date.parse(expires) <= Date.now() || (starts && Date.parse(expires) <= Date.parse(starts)))
        ? 'Choose a time in the future and after the start, or leave it empty.'
        : null,
    note: note.trim().length > 500 ? 'Keep the note to 500 characters.' : null,
    days: daysProblem(opt(days), skipNow),
    price: checkout && !/^pri_[a-z0-9]{1,64}$/.test(priceId.trim()) ? 'Enter the Paddle price ID, like pri_01h…' : null,
    gives: !itemId && badgeIds.length + paintIds.length + eventIds.length === 0 && !opt(days) ? 'Select a shop item, an event, a badge or paint, or days of subscription.' : null,
  });
  // What the form shows: only the mistakes on steps already tried.
  const errors = $derived(shownProblems(problems, tried));
  // Anything typed or picked: Escape and a click outside ask before throwing it away.
  const dirty = $derived(
    !!(name || prefix || own || maxUses || starts || expires || note || itemId || days || checkout || skip || priceId || badgeIds.length || paintIds.length) ||
      mode !== 'generate' || amount !== '10' || length !== '12' || uses !== '1' || perAccount !== '1',
  );
  const shape = $derived(custom ? (customCode(own) ?? 'YOUR-CODE') : codeShape(prefix, num(length) || 0));

  function make(d: { shopItems: { id: string; name: string }[]; catalog: Catalog; events: { id: string; title: string }[] }) {
    catalog = d.catalog;
    itemChoices = d.shopItems;
    eventChoices = d.events;
    // The event's Grant tab links here with ?event=<id>.
    const asked = route.url.searchParams.get('event');
    eventIds = asked && d.events.some((e) => e.id === asked) ? [asked] : [];
    mode = 'generate';
    name = '';
    prefix = '';
    amount = '10';
    length = '12';
    own = '';
    uses = '1';
    maxUses = '';
    perAccount = '1';
    starts = '';
    expires = '';
    note = '';
    itemId = '';
    badgeIds = [];
    paintIds = [];
    days = '';
    checkout = false;
    skip = false;
    renew = true;
    priceId = '';
    step = 0;
    tried = [false, false];
    formatOpen = false;
    expiryPick = '';
    problem = null;
    dialog?.open();
  }

  async function focusFirst(invalidOnly = false) {
    await tick();
    const root = dialog?.element();
    (root?.querySelector<HTMLElement>('[aria-invalid="true"]') ?? (invalidOnly ? null : root?.querySelector<HTMLElement>('.body input, .body [role="radio"][tabindex="0"]')))?.focus();
  }
  /** Checks the steps up to `upTo`; on a mistake goes to its step, opens what hides it and focuses it. */
  async function check(upTo: number): Promise<boolean> {
    tried = tried.map((t, i) => t || i <= upTo);
    const bad = firstBadStep(problems, upTo);
    if (bad < 0) return true;
    step = bad;
    if (FORMAT_FIELDS.some((f) => problems[f as keyof typeof problems])) formatOpen = true;
    // The errors render after `tried` flips: wait for them before looking for the first one.
    await focusFirst(true);
    return false;
  }
  async function forward() {
    if (!(await check(0))) return;
    step = 1;
    await focusFirst();
  }
  async function back() {
    step = 0;
    await focusFirst();
  }

  // Arriving from an event's Grant tab (?event=<id>) opens the form with that event picked.
  let opened = false;
  $effect(() => {
    if (opened || !L.data || !dialog || !route.url.searchParams.get('event')) return;
    opened = true;
    make(L.data);
  });

  // Expiry quick picks, counted from the start (or now).
  const EXPIRY = [
    { value: '1', label: '1 day' },
    { value: '7', label: '7 days' },
    { value: '30', label: '30 days' },
    { value: 'month', label: 'Month end' },
    { value: 'never', label: 'Never' },
  ];
  const DAYS = [7, 30, 90].map((n) => ({ value: String(n), label: daysText(n) }));
  function pickExpiry(v: string) {
    expiryPick = v;
    if (v === 'never') expires = '';
    else expireIn(v === 'month' ? 'month' : Number(v));
  }
  function expireIn(daysFrom: number | 'month') {
    const from = starts ? new Date(starts) : new Date();
    const d = new Date(from);
    if (daysFrom === 'month') {
      d.setMonth(d.getMonth() + 1, 0);
      d.setHours(23, 59, 0, 0);
    } else d.setDate(d.getDate() + daysFrom);
    expires = toLocalInput(d);
  }

  // The one view of the plain codes.
  let codesDialog: CodesDialog;

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    // Enter on the first step goes on; the one mutation is sent from the last.
    if (step < BATCH_STEPS.length - 1) return void forward();
    if (!(await check(BATCH_STEPS.length - 1))) return;
    saving = true;
    problem = null;
    try {
      const r = (
        await gql(CREATE_CODE_BATCH, {
          input: {
            name: name.trim(),
            prefix: custom ? '' : prefix.trim().toUpperCase(),
            code: custom ? customCode(own) : null,
            count: custom ? 1 : num(amount),
            length: custom ? null : num(length),
            usesPerCode: num(uses),
            maxUses: opt(maxUses),
            perAccountLimit: opt(perAccount),
            startsAt: fromLocalInput(starts),
            expiresAt: fromLocalInput(expires),
            note: note.trim() || null,
            itemId: itemId || null,
            badgeIds,
            paintIds,
            eventIds,
            subscriptionDays: opt(days),
            requiresCheckout: checkout,
            skipCheckout: skipNow,
            ...(trial ? { autoRenew: renew } : {}),
            checkoutPriceId: checkout ? priceId.trim() : null,
          },
        })
      ).createCodeBatch;
      dialog?.close();
      codesDialog.show(r.batch.name, r.codes, r.batch.id ? codesCsv(r.batch, r.codes) : null, Boolean(r.batch.custom));
      await L.reload();
      loadShopCounts();
    } catch (err) {
      problem = staffMessage(err);
    } finally {
      saving = false;
    }
  }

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

  // The picked batch's codes and redemptions, loaded when it opens.
  type Codes = RedeemCodesQuery['redeemCodes'];
  type Uses = CodeRedemptionsQuery['codeRedemptions'];
  let detail = $state<{ id: string; codes: Codes | null; uses: Uses | null; error: string | null } | null>(null);
  let tab = $state<'codes' | 'uses'>('codes');
  $effect(() => {
    const id = pickedId;
    if (!id) {
      detail = null;
      return;
    }
    if (detail?.id === id) return;
    detail = { id, codes: null, uses: null, error: null };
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

  async function copyCode(text: string) {
    notify((await copy(text)) ? 'Code copied.' : 'Couldn’t copy. Select the code instead.', false);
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
  const codeLabel = (b: Batch) => (b.custom ? (b.customCode ?? '') : `${b.prefix ? `${b.prefix}-` : ''}${'X'.repeat(4)}…`);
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
              <tr><th>Batch</th><th class="num" style="width:64px">Codes</th><th class="num" style="width:110px">Used</th><th style="width:100px">Status</th><th style="width:100px">Expires</th></tr>
            </thead>
            <tbody bind:this={body} use:gridKeys={'tr[data-item]'}>
              {#each rows as b, n (b.id)}
                {@const st = batchState(b)}
                {@const u = batchUsage(b)}
                <tr data-row data-item={b.id} aria-selected={b.id === pickedId} tabindex={(pickedBatch ? b.id === pickedId : n === 0) ? 0 : -1}
                  onclick={() => pick(b.id)} onkeydown={(e) => rowKey(e, b.id)}>
                  <td class="ell pk"><span class="txt"><span class="nm"><bdi>{clean(b.name)}</bdi><span class="pre">{codeLabel(b)}</span>{#if b.requiresCheckout}<span class="tag">Checkout</span>{:else if daysKind(b)}<span class="tag kind">{daysKind(b)}</span>{/if}{#if noRenew(b)}<span class="tag kind">No auto-renew</span>{/if}</span><span class="sub"><bdi>{gives(b)}</bdi></span></span></td>
                  <td class="num" data-l="Codes">{count(b.codeCount)}</td>
                  <td class="num" data-l="Used">{count(u.used)} of {count(u.total)}{#if b.pending}<span class="dim"> +{count(b.pending)}</span>{/if}</td>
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
      <p class="none">Select a batch to see its codes and redemptions, revoke a code, or disable it.</p>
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
            <p class="adm-flags"><span class:ok={st === 'Active'}>{st}</span>{#if b.requiresCheckout}<span>Checkout first</span>{:else if daysKind(b)}<span>{daysKind(b)}</span>{/if}{#if noRenew(b)}<span>No auto-renew</span>{/if}<span class="adm-num">{codeLabel(b)}</span></p>
            {#if b.custom && b.customCode}
              <div class="own"><code>{b.customCode}</code><button class="ui-btn secondary small" type="button" onclick={() => copyCode(b.customCode ?? '')}><Icon name="copy" size={14} />Copy</button></div>
            {/if}
            {#if b.note}<p class="note-text"><bdi>{clean(b.note)}</bdi></p>{/if}
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Usage</h3>
            <dl class="adm-kv">
              <dt>Codes</dt><dd>{count(b.codeCount)}{#if b.disabledCodes}<span class="dim"> ({count(b.disabledCodes)} revoked)</span>{/if}</dd>
              <dt>Uses per code</dt><dd>{count(b.usesPerCode)}</dd>
              <dt>Total limit</dt><dd>{b.maxUses != null ? count(b.maxUses) : 'None'}</dd>
              <dt>Per account</dt><dd>{b.perAccountLimit != null ? `${count(b.perAccountLimit)} ${b.perAccountLimit === 1 ? 'code' : 'codes'}` : 'No limit'}</dd>
              <dt>Used</dt><dd>{count(u.used)} of {count(u.total)}</dd>
              {#if b.pending}<dt>In checkout</dt><dd>{count(b.pending)}</dd>{/if}
              <dt>Unused</dt><dd>{count(u.left)}</dd>
            </dl>
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Details</h3>
            <dl class="adm-kv">
              <dt>Grants</dt><dd class="txt">{gives(b)}</dd>
              {#if b.requiresCheckout}<dt>Checkout</dt><dd class="mono">{b.checkoutPriceId}</dd>{:else if daysKind(b)}<dt>Redeeming</dt><dd class="txt">{daysKind(b) === 'Free trial' ? 'Free trial: opens a 0$ Polar checkout' : 'No checkout: days given at once'}</dd>{#if daysKind(b) === 'Free trial'}<dt>Renewal</dt><dd class="txt">{noRenew(b) ? 'No auto-renew after the trial' : 'Renews after the trial'}</dd>{/if}{/if}
              <dt>Starts</dt><dd class="mono">{b.startsAt ? dateTime(b.startsAt) : 'When made'}</dd>
              <dt>Expires</dt><dd class="mono">{b.expiresAt ? dateTime(b.expiresAt) : 'Never'}</dd>
              {#if !b.custom}<dt>Length</dt><dd>{count(b.codeLength)} characters</dd>{/if}
              {#if b.disabledAt}<dt>Disabled</dt><dd class="mono">{dateTime(b.disabledAt)}</dd>{/if}
              <dt>Created</dt><dd class="mono">{dateTime(b.createdAt)}</dd>
              {#if b.createdBy}<dt>Created by</dt><dd class="txt"><bdi>{clean(b.createdBy.displayName)}</bdi></dd>{/if}
              <dt>ID</dt><dd class="mono">{b.id}</dd>
            </dl>
          </section>
          {#if mayDisable}
          <section class="adm-sec">
            <div class="adm-acts row">
              {#if b.disabledAt}
                <button class="ui-btn secondary small" type="button" disabled={busy} onclick={() => setDisabled(b, false)}>Enable</button>
              {:else}
                <Confirm small label="Disable" confirm="Click again to disable all codes" {busy} onconfirm={() => setDisabled(b, true)} />
              {/if}
            </div>
          </section>
          {/if}
          <section class="adm-sec">
            <Segmented label="Show" size="s" options={[{ value: 'codes', label: 'Codes' }, { value: 'uses', label: 'Redemptions' }]} value={tab} onchange={(v) => (tab = v)} />
            {#if !detail || (!detail.codes && !detail.error)}
              <p class="none" aria-busy="true">Loading…</p>
            {:else if detail.error}
              <p class="problem" role="alert">{detail.error}</p>
            {:else if tab === 'codes' && detail.codes}
              <ul class="list" aria-label="Codes">
                {#each detail.codes.items as c (c.id)}
                  <li class:off={c.disabledAt}>
                    <code>{c.hint}</code>
                    <span class="dim">{count(c.uses)} of {count(b.usesPerCode)}{c.pending ? ` +${count(c.pending)}` : ''}</span>
                    {#if !mayDisable}
                      {#if c.disabledAt}<span class="dim">Revoked</span>{/if}
                    {:else if c.disabledAt}
                      <button class="ui-btn secondary small" type="button" disabled={codeBusy === c.id} onclick={() => revoke(c.id, false)}>Restore</button>
                    {:else}
                      <Confirm small label="Revoke" confirm="Click again to revoke" busy={codeBusy === c.id} onconfirm={() => revoke(c.id, true)} />
                    {/if}
                  </li>
                {/each}
              </ul>
              {#if detail.codes.total > detail.codes.items.length}<p class="none">First {count(detail.codes.items.length)} of {count(detail.codes.total)} codes.</p>{/if}
              {#if !b.custom}<p class="hint">Generated codes are only shown when made. These are their last four characters.</p>{/if}
            {:else if detail.uses}
              {#if !detail.uses.items.length}
                <p class="none">Nobody has used these codes yet.</p>
              {:else}
                <ul class="list" aria-label="Redemptions">
                  {#each detail.uses.items as r (r.codeId + (r.account?.id ?? ''))}
                    <li>
                      <span class="who"><bdi>{r.account ? clean(r.account.displayName) || r.account.id : 'Deleted account'}</bdi></span>
                      <code>{r.codeHint}</code>
                      <span class="dim mono">{r.status === 'PENDING' ? `In checkout until ${dateTime(r.heldUntil ?? r.redeemedAt)}` : dateTime(r.completedAt ?? r.redeemedAt)}</span>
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

  <Dialog bind:this={dialog} title="New codes" wide class="batch-dialog" busy={saving} guard={dirty} onsubmit={save}>
    <ol class="steps" aria-label="Steps">
      {#each BATCH_STEPS as st, i (st.label)}
        <li class:on={step === i} class:done={step > i} aria-current={step === i ? 'step' : undefined}>
          {#if i < step}<button type="button" onclick={back}><span class="no">{i + 1}</span>{st.label}</button>{:else}<span class="st"><span class="no">{i + 1}</span>{st.label}</span>{/if}
        </li>
      {/each}
    </ol>
    {#if step === 0}
      <div>
          <label class="adm-lv">
            <span class="l">Name<small>For staff</small></span>
            <span class="v"><input class="ui-input" bind:value={name} maxlength="64" aria-invalid={errors.name ? 'true' : undefined} />{#if errors.name}<span class="ui-error" role="alert">{errors.name}</span>{/if}</span>
          </label>
        <div class="adm-lv">
          <span class="l" id="cb-days">Subscription<small>Days, added after a running one</small></span>
          <span class="v picks">
            <input class="ui-input adm-num" inputmode="numeric" bind:value={days} placeholder="None" aria-labelledby="cb-days" aria-invalid={errors.days ? 'true' : undefined} />
            <Segmented label="Subscription days" size="s" options={DAYS} value={days.trim()} onchange={(v) => (days = v)} />
            {#if errors.days}<span class="ui-error" role="alert">{errors.days}</span>{/if}
            {#if days.trim() && !checkout && !skipNow}<span class="ui-hint">Redeeming opens a 0$ Polar checkout. The subscription renews at the regular price unless it is cancelled before the days end.</span>{/if}
          </span>
        </div>
        {#if trial}
          <div class="adm-lv">
            <span class="l">Renewal</span>
            <span class="v">
              <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" bind:checked={renew} aria-describedby="cb-renew-hint" />Auto-renew after the trial</label>
              <span class="ui-hint" id="cb-renew-hint">{renew ? 'The subscription renews at the regular price when the trial ends, unless it is cancelled.' : 'The subscription ends when the trial does. The person can turn renewal on again.'}</span>
            </span>
          </div>
        {/if}
        {#if canSkip}
          <div class="adm-lv">
            <span class="l">Payment step</span>
            <span class="v">
              <label class="ui-check"><input type="checkbox" bind:checked={skip} disabled={checkout || !days.trim()} aria-describedby="cb-skip-hint" />Skip the payment step</label>
              <span class="ui-hint" id="cb-skip-hint">The days are given at once, with no checkout and no renewal.</span>
            </span>
          </div>
        {/if}
        {#if itemChoices.length}
          <label class="adm-lv">
            <span class="l">Shop item</span>
            <span class="v">
              <select class="ui-input" bind:value={itemId}>
                <option value="">No shop item</option>
                {#each itemChoices as i (i.id)}<option value={i.id}>{clean(i.name)}</option>{/each}
              </select>
            </span>
          </label>
        {/if}
        {#if eventChoices.length}
          <div class="adm-lv top">
            <span class="l">Events<small>Each gives its set, badges and paints</small></span>
            <div class="v evs" role="group" aria-label="Events">
              {#each eventChoices as ev (ev.id)}
                <label class="ev"><input type="checkbox" value={ev.id} checked={eventIds.includes(ev.id)} onchange={(e) => (eventIds = e.currentTarget.checked ? [...eventIds, ev.id] : eventIds.filter((x) => x !== ev.id))} /><bdi>{clean(ev.title)}</bdi></label>
              {/each}
            </div>
          </div>
        {/if}
        {#if catalog}
          <CosmeticsPick badges={[...catalog.badges.values()]} paints={[...catalog.paints.values()]} bind:badgeIds bind:paintIds error={errors.gives} />
        {:else if errors.gives}
          <p class="ui-error" role="alert">{errors.gives}</p>
        {/if}
      </div>
      <div class="sect">
          <label class="ui-check"><input type="checkbox" bind:checked={checkout} />Redeeming goes through a Paddle checkout first</label>
          <p class="hint">Like the cyex deck’s Supporter+ codes: the person enters payment details in Paddle’s checkout (for example a free trial of a subscription price), and the code gives its rewards only once Paddle confirms it. A use is held for an hour while the checkout is open.</p>
          {#if checkout}
            <label class="adm-lv">
              <span class="l">Paddle price<small>pri_…</small></span>
              <span class="v"><input class="ui-input mono" bind:value={priceId} maxlength="68" autocomplete="off" spellcheck="false" placeholder="pri_01h…" aria-invalid={errors.price ? 'true' : undefined} />{#if errors.price}<span class="ui-error" role="alert">{errors.price}</span>{/if}</span>
            </label>
          {/if}
        </div>
    {:else}
      <div>
        {#if formatOpen}
          <div class="adm-lv">
            <span class="l">Code format<small>{formatLine(custom, shape, num(amount), num(length))}</small></span>
            <span class="v"><Segmented label="Kind" size="s" options={[{ value: 'generate', label: 'Generate codes' }, { value: 'custom', label: 'My own code' }]} value={mode} onchange={(v) => (mode = v)} /></span>
          </div>
          {#if custom}
            <label class="adm-lv">
              <span class="l">Code<small>4 to 32, letters, digits, dashes</small></span>
              <span class="v"><input class="ui-input mono" bind:value={own} maxlength="32" autocapitalize="characters" autocomplete="off" spellcheck="false" aria-invalid={errors.own ? 'true' : undefined} />{#if errors.own}<span class="ui-error" role="alert">{errors.own}</span>{/if}</span>
            </label>
          {:else}
            <label class="adm-lv">
              <span class="l">Prefix<small>Optional, up to 12</small></span>
              <span class="v"><input class="ui-input mono" bind:value={prefix} maxlength="12" autocapitalize="characters" autocomplete="off" aria-invalid={errors.prefix ? 'true' : undefined} />{#if errors.prefix}<span class="ui-error" role="alert">{errors.prefix}</span>{/if}</span>
            </label>
            <label class="adm-lv">
              <span class="l">How many codes<small>1 to 1.000</small></span>
              <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={amount} aria-invalid={errors.amount ? 'true' : undefined} />{#if errors.amount}<span class="ui-error" role="alert">{errors.amount}</span>{/if}</span>
            </label>
            <label class="adm-lv">
              <span class="l">Length<small>{LENGTH_MIN} to {LENGTH_MAX} characters</small></span>
              <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={length} aria-invalid={errors.length ? 'true' : undefined} />{#if errors.length}<span class="ui-error" role="alert">{errors.length}</span>{/if}</span>
            </label>
          {/if}
        {:else}
          <div class="adm-lv">
            <span class="l">Code format</span>
            <span class="v fmt"><code aria-live="polite">{formatLine(custom, shape, num(amount), num(length))}</code><button class="ui-btn secondary small" type="button" aria-expanded="false" onclick={() => ((formatOpen = true), void focusFirst())}>Change</button></span>
          </div>
        {/if}
      </div>
      <div class="sect">
          <label class="adm-lv">
            <span class="l">Uses per code<small>Once per account</small></span>
            <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={uses} aria-invalid={errors.uses ? 'true' : undefined} />{#if errors.uses}<span class="ui-error" role="alert">{errors.uses}</span>{/if}</span>
          </label>
          <label class="adm-lv">
            <span class="l">Total uses<small>Empty: no total limit</small></span>
            <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={maxUses} aria-invalid={errors.maxUses ? 'true' : undefined} />{#if errors.maxUses}<span class="ui-error" role="alert">{errors.maxUses}</span>{/if}</span>
          </label>
          <label class="adm-lv">
            <span class="l">Codes per account<small>Empty: no limit</small></span>
            <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={perAccount} aria-invalid={errors.perAccount ? 'true' : undefined} />{#if errors.perAccount}<span class="ui-error" role="alert">{errors.perAccount}</span>{/if}</span>
          </label>
          <label class="adm-lv">
            <span class="l">Starts<small>Empty: now · your time zone</small></span>
            <span class="v"><input class="ui-input" type="datetime-local" bind:value={starts} aria-invalid={errors.starts ? 'true' : undefined} />{#if errors.starts}<span class="ui-error" role="alert">{errors.starts}</span>{/if}</span>
          </label>
        <div class="adm-lv">
          <span class="l" id="cb-exp">Expires<small>Empty: never</small></span>
          <span class="v picks">
            <input class="ui-input" type="datetime-local" bind:value={expires} oninput={() => (expiryPick = '')} aria-labelledby="cb-exp" aria-invalid={errors.expires ? 'true' : undefined} />
            <Segmented label="Expire after" size="s" options={EXPIRY} value={expires ? expiryPick : 'never'} onchange={pickExpiry} />
            {#if errors.expires}<span class="ui-error" role="alert">{errors.expires}</span>{/if}
          </span>
        </div>
        <label class="adm-lv">
          <span class="l">Note<small>Staff only · {count(note.trim().length)} / 500</small></span>
          <span class="v"><textarea class="ui-input" rows="2" bind:value={note} maxlength="500" aria-invalid={errors.note ? 'true' : undefined}></textarea>{#if errors.note}<span class="ui-error" role="alert">{errors.note}</span>{/if}</span>
        </label>
      </div>
    {/if}
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()}>Cancel</button>
      {#if step === 0}
        <button class="ui-btn primary" type="submit">Next</button>
      {:else}
        <button class="ui-btn secondary" type="button" onclick={back}>Back</button>
        <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Creating…' : custom ? 'Create code' : 'Create codes'}</button>
      {/if}
    {/snippet}
  </Dialog>

  <CodesDialog bind:this={codesDialog} />
</Gate>

<style>
  .stack { table-layout: fixed; }
  tr[aria-selected='true'] .pk { font-weight: 700; }
  .txt { display: grid; line-height: 1.25; }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  .none, .hint { margin: 0; padding: 8px 0; font-size: var(--t-small); color: var(--dim); }
  .adm-ip-head + .none { padding: 16px; }
  .pre { margin-left: 6px; font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); }
  .tag { margin-left: 6px; font-size: var(--t-fine); font-weight: 600; color: var(--accent-text); }
  .v .ui-hint { flex: 1 1 100%; }
  .tag.kind { color: var(--muted); }
  .pk { font-weight: 600; }
  .dim { color: var(--dim); }
  /* The two steps: a quiet numbered line under the title; the current one is bold, a finished one is a way back. */
  .steps { display: flex; flex-wrap: wrap; gap: 4px 16px; margin: -6px 0 0; padding: 0 0 10px; list-style: none; border-bottom: 1px solid var(--border); font-size: var(--t-small); color: var(--dim); }
  .steps li { display: flex; min-width: 0; }
  .steps .st, .steps button { display: inline-flex; align-items: center; gap: 8px; min-height: var(--ctl-s); padding: 0; border: 0; background: none; font: inherit; color: inherit; }
  .steps button { cursor: pointer; color: var(--muted); border-radius: var(--radius); }
  .steps button:active { opacity: .6; }
  .steps .on { color: var(--text); font-weight: 700; }
  .no { display: inline-grid; place-items: center; width: 20px; height: 20px; border: 1px solid var(--border-strong); border-radius: 50%; font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 600; }
  .steps .on .no { border-color: var(--accent-border); color: var(--accent-text); }
  @media (hover: hover) { .steps button:hover { color: var(--text); } }
  :global(html[data-input='touch']) .steps .st, :global(html[data-input='touch']) .steps button { min-height: 44px; }
  .sect { border-top: 1px solid var(--border); }
  /* Room for a field and its quick picks side by side; the second step is shorter, so the footer stays at the
     bottom of the size the dialog opened at (it never shrinks while open). */
  :global(.batch-dialog.ui-dialog) { width: min(720px, calc(100vw - 24px)); }
  :global(.batch-dialog[open]) { display: flex; flex-direction: column; }
  :global(.batch-dialog > form) { flex: 1 0 auto; grid-template-rows: minmax(0, 1fr) auto; }
  :global(.batch-dialog .body) { align-content: start; }
  /* Quick picks take their own full line under the field, in equal segments that wrap to a second
     row when the line is too short for them: nothing scrolls sideways or is cut off. */
  .adm-lv .v { --seg-h: var(--ctl-h); }
  .picks :global(.seg) { flex: 1 1 100%; display: grid; grid-template-columns: repeat(auto-fit, minmax(88px, 1fr)); overflow: visible; }
  .picks :global(.seg button) { min-width: 0; padding-inline: 4px; }
  .fmt code { flex: 1 1 200px; min-width: 0; font-family: var(--font-mono); font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; }
  .mono { font-family: var(--font-mono); }
  .adm-lv .v .ui-input { flex: 1 1 180px; min-width: 0; }
  .adm-lv .v .ui-input.adm-num { flex: 0 1 96px; }
  .adm-lv .v .ui-error { flex-basis: 100%; }
  .evs { display: grid; gap: 4px; }
  .ev { display: flex; align-items: center; gap: 8px; min-height: 28px; font-size: var(--t-small); }
  .adm-lv.top { align-items: start; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .own { display: flex; align-items: center; gap: 8px; margin-top: 8px; }
  .own code { flex: 1; min-width: 0; padding: 6px 8px; border: 1px solid var(--border); border-radius: var(--radius); font-family: var(--font-mono); font-size: var(--t-ui); overflow-wrap: anywhere; }
  .note-text { margin: 8px 0 0; font-size: var(--t-small); color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
  .list { list-style: none; margin: 8px 0 0; padding: 0; display: grid; border-top: 1px solid var(--border); }
  .list li { display: flex; align-items: center; gap: 10px; min-height: 40px; border-bottom: 1px solid var(--border); font-size: var(--t-small); min-width: 0; }
  .list li code { font-family: var(--font-mono); flex: none; }
  .list li .dim { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list li.off code { text-decoration: line-through; color: var(--dim); }
  .who { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  textarea.ui-input { resize: vertical; min-height: 56px; }
  .ui-check { display: flex; align-items: center; gap: 8px; min-height: 32px; font-size: var(--t-small); }
</style>
