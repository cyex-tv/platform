<script lang="ts">
  // The code creator (codes.manage or codes.create, ADR 0047 and 0059), laid out like the cyex deck's New code
  // form: small cards on the left (Code, Gives, Valid, For staff) and, from 900px, a sticky side on the right
  // with a live preview of the code as the person will see it and Cancel / Create under it. Narrower, the
  // preview comes first, then the cards, and the buttons stick to the foot of the dialog.
  //   Code: generated codes (a length of 6 to 12 as a slider and a number, how many, an optional prefix that
  //     counts in the length) or "Use my own code" (6 to 12 letters and digits, one string, checked as typed).
  //     The preview shows an example the browser makes; the real codes are made by the server.
  //   Gives: one row per kind of reward (subscription days with quick picks, badges and paints, a shop item,
  //     event sets), added with the chips under them; and the Paddle checkout gate.
  //   Valid: starts later, expires (with quick picks), uses per code, and the total and per-account limits,
  //     each revealed by its tick box; the time zone is named in the card's header.
  //   For staff: the batch's name and an optional note with its counter.
  // Mistakes show after the first Create, next to their field, and the first one is focused.
  import { tick } from 'svelte';
  import { slide } from 'svelte/transition';
  import { clampLength, codeBits, defaultLength, codeGroups, customCode, customProblem, daysText, exampleCode, LENGTH_DEFAULT, redeemLink, LENGTH_MAX, LENGTH_MIN, PREFIX_MAX, RANDOM_MIN, renewalApplies } from '$lib/admin/shop-codes';
  import { creatorProblems, FIELD_OF } from '$lib/admin/codes/creator-problems';
  import { fold, num, opt, reveal, type Kind } from '$lib/admin/codes/creator';
  import CodeTicket from '$lib/admin/codes/CodeTicket.svelte';
  import GivesCard from '$lib/admin/codes/GivesCard.svelte';
  import Picks from '$lib/admin/codes/Picks.svelte';
  import ValidCard from '$lib/admin/codes/ValidCard.svelte';
  import { copy } from '$lib/clipboard.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import type { Badge, Catalog, Paint } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import { fromLocalInput } from '$lib/shop/shop';
  import { notify } from '$lib/tool/notices.svelte';


  export type CreatorInput = Record<string, unknown>;
  type Props = {
    /** May skip the payment step (subscriptions.grant). */
    canSkip: boolean;
    /** Sends the input; throws the staff message on a mistake. */
    oncreate: (input: CreatorInput) => Promise<void>;
  };
  let { canSkip, oncreate }: Props = $props();

  const AMOUNT_PICKS = [1, 10, 100, 1000];
  let dialog = $state<Dialog>();
  let catalog = $state<Catalog | null>(null);
  let itemChoices = $state<{ id: string; name: string }[]>([]);
  let eventChoices = $state<{ id: string; title: string }[]>([]);

  // Code
  let own = $state(false);
  let length = $state(LENGTH_DEFAULT);
  let lenText = $state(String(LENGTH_DEFAULT));
  // Random characters for the example: the prefix, then as many of these as the length leaves.
  let tail = $state(exampleCode('', LENGTH_MAX));
  let custom = $state('');
  let prefixOn = $state(false);
  let prefix = $state('');
  let amount = $state('1');
  let said = $state('');
  // Gives
  let rows = $state<Kind[]>([]);
  let days = $state('');
  let renew = $state(true);
  let skip = $state(false);
  let itemId = $state('');
  let badgeIds = $state<string[]>([]);
  let paintIds = $state<string[]>([]);
  let eventIds = $state<string[]>([]);
  let checkout = $state(false);
  let priceId = $state('');
  // Valid
  let startsOn = $state(false);
  let starts = $state('');
  let expiresOn = $state(false);
  let expires = $state('');
  let expiryPick = $state('');
  let uses = $state('1');
  let maxOn = $state(false);
  let maxUses = $state('');
  let perOn = $state(true);
  let perAccount = $state('1');
  // For staff
  let name = $state('');
  let note = $state('');

  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let clock = $state(Date.now());

  /** Opens the creator, empty, with these choices (and `eventId` already picked when it is one of them). */
  export async function open(d: { catalog: Catalog; shopItems: { id: string; name: string }[]; events: { id: string; title: string }[] }, eventId: string | null = null) {
    catalog = d.catalog;
    itemChoices = d.shopItems;
    eventChoices = d.events;
    own = false;
    length = LENGTH_DEFAULT;
    lenText = String(LENGTH_DEFAULT);
    lengthSet = false;
    custom = '';
    prefixOn = false;
    prefix = '';
    tail = exampleCode('', LENGTH_MAX);
    amount = '1';
    said = '';
    const picked = eventId && d.events.some((e) => e.id === eventId) ? [eventId] : [];
    rows = picked.length ? ['events'] : [];
    eventIds = picked;
    days = '';
    renew = true;
    skip = false;
    itemId = '';
    badgeIds = [];
    paintIds = [];
    checkout = false;
    priceId = '';
    startsOn = false;
    starts = '';
    expiresOn = false;
    expires = '';
    expiryPick = '';
    uses = '1';
    maxOn = false;
    maxUses = '';
    perOn = true;
    perAccount = '1';
    name = '';
    note = '';
    tried = false;
    problem = null;
    clock = Date.now();
    dialog?.open();
    await tick();
    dialog?.element()?.querySelector<HTMLElement>('#cc-len')?.focus();
  }

  // The preview's "now" moves on twice a minute while the creator is open.
  $effect(() => {
    const t = setInterval(() => (clock = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  // ---- the code
  const prefixNow = $derived(prefixOn ? prefix.trim().toUpperCase() : '');
  const example = $derived(prefixNow + tail.slice(0, Math.max(0, length - prefixNow.length)));
  async function regenerate() {
    tail = exampleCode('', LENGTH_MAX);
    await tick();
    said = `New example: ${codeGroups(example).join(' ')}`;
  }
  // Whether the length was picked by hand (slider, number), so a prefix no longer moves it.
  let lengthSet = false;
  function setLength(n: number, byHand = true) {
    if (byHand) lengthSet = true;
    const next = clampLength(n);
    lenText = String(next);
    length = next;
  }
  function lenKey(e: KeyboardEvent) {
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      setLength(length + (e.key === 'ArrowUp' ? 1 : -1));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      setLength(Number(lenText));
    }
  }
  function lenInput(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    lenText = el.value.replace(/\D/g, '').slice(0, 2);
    el.value = lenText;
    // A whole length in range applies at once; "1" on the way to "12" waits.
    const n = Number(lenText);
    if (lenText && n >= LENGTH_MIN && n <= LENGTH_MAX) setLength(n);
  }
  function typedCode(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    const at = el.selectionStart;
    custom = el.value.toUpperCase();
    el.value = custom;
    if (at != null) el.setSelectionRange(at, at);
  }
  function typedPrefix(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    prefix = el.value.toUpperCase();
    el.value = prefix;
    // A prefix makes the codes longer: 8 random characters after it, up to 12 (as the API's default),
    // unless the length was set by hand; never fewer than 6 random ones.
    const p = prefix.trim().length;
    if (p > PREFIX_MAX || !/^[A-Z0-9]*$/.test(prefix.trim())) return;
    if (!lengthSet) setLength(defaultLength(p), false);
    else if (length < p + RANDOM_MIN) setLength(p + RANDOM_MIN, false);
  }

  // ---- checks
  const hasDays = $derived(rows.includes('days') && !!days.trim());
  const skipNow = $derived(canSkip && skip && !checkout && hasDays);
  const trial = $derived(renewalApplies(hasDays, skipNow, checkout));
  const daysValue = $derived(rows.includes('days') ? opt(days) : null);
  const problems = $derived(
    creatorProblems({ own, custom, prefixOn, prefix, length, amount, rows, days, daysValue, skipNow, itemId, badgeIds, paintIds, eventIds, checkout, priceId, startsOn, starts, expiresOn, expires, uses, maxOn, maxUses, perOn, perAccount, name, note }, clock),
  );
  const errors = $derived(tried ? problems : (Object.fromEntries(Object.keys(problems).map((k) => [k, null])) as typeof problems));
  // A typed code shows what can never be right at once, the rest after Create.
  const ownCheck = $derived(errors.own ?? (own ? customProblem(custom, true) : null));
  const ownCount = $derived(custom.trim().length);
  const dirty = $derived(!!(name || note || custom || prefix || rows.length || days || checkout || priceId || starts || expires || maxUses) || own || amount !== '1' || length !== LENGTH_DEFAULT || uses !== '1');


  // ---- the preview: the code as it will be shared
  const ticketCode = $derived(own ? customCode(custom) ?? custom.trim().toUpperCase() : example);
  const many = $derived(!own && num(amount) > 1 ? num(amount) : 0);
  const split = (iso: string) => {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return null;
    return { day: d.toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' }), time: d.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' }) };
  };
  const from = $derived(startsOn && starts ? split(starts) : null);
  const until = $derived(expiresOn && expires ? split(expires) : null);
  const usesN = $derived(num(uses));
  const daysLine = $derived(
    daysValue && !Number.isNaN(daysValue) ? `${daysText(daysValue)}${checkout ? ', after the Paddle checkout' : skipNow ? ', at once' : `, as a free trial${renew ? '' : ' without renewal'}`}` : 'Days to set',
  );
  const pickedBadges = $derived(catalog ? badgeIds.map((id) => catalog!.badges.get(id)).filter((b): b is Badge => !!b) : []);
  const pickedPaints = $derived(catalog ? paintIds.map((id) => catalog!.paints.get(id)).filter((p): p is Paint => !!p) : []);
  const itemName = $derived(itemChoices.find((i) => i.id === itemId)?.name ?? null);
  const eventNames = $derived(eventChoices.filter((e) => eventIds.includes(e.id)).map((e) => e.title));
  const summary = $derived(
    [
      own ? (customCode(custom) ? `code ${custom.trim().toUpperCase()}` : 'your own code') : `${many ? `${count(many)} codes` : 'one code'} of ${length} characters`,
      rows.includes('days') ? daysLine : '',
      itemName ? clean(itemName) : '',
      pickedBadges.length ? `${pickedBadges.length} ${pickedBadges.length === 1 ? 'badge' : 'badges'}` : '',
      pickedPaints.length ? `${pickedPaints.length} ${pickedPaints.length === 1 ? 'paint' : 'paints'}` : '',
      eventNames.length ? `${eventNames.length} event ${eventNames.length === 1 ? 'set' : 'sets'}` : '',
      from ? `from ${from.day} ${from.time}` : 'from now',
      until ? `until ${until.day} ${until.time}` : 'no expiry',
    ]
      .filter(Boolean)
      .join(', '),
  );
  let spoken = $state('');
  $effect(() => {
    const text = summary;
    const t = setTimeout(() => (spoken = text), 700);
    return () => clearTimeout(t);
  });
  async function copyOwn(link = false) {
    const c = customCode(custom);
    if (!c) return;
    const ok = await copy(link ? redeemLink(c) : c);
    notify(ok ? (link ? 'Link copied.' : 'Code copied.') : 'Couldn’t copy. Select the code instead.', false);
  }

  function firstInvalid(): HTMLElement | null {
    const root = dialog?.element();
    if (!root) return null;
    let first: HTMLElement | null = null;
    for (const key of Object.keys(FIELD_OF) as (keyof typeof problems)[]) {
      if (!problems[key]) continue;
      const el = root.querySelector<HTMLElement>(FIELD_OF[key]);
      if (el && (!first || first.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING)) first = el;
    }
    return first;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (Object.values(problems).some(Boolean)) {
      await tick();
      firstInvalid()?.focus();
      return;
    }
    saving = true;
    problem = null;
    try {
      await oncreate({
        name: name.trim(),
        prefix: own ? '' : prefixNow,
        code: own ? customCode(custom) : null,
        count: own ? 1 : num(amount),
        length: own ? null : length,
        usesPerCode: num(uses),
        maxUses: maxOn ? opt(maxUses) : null,
        perAccountLimit: perOn ? opt(perAccount) : null,
        startsAt: startsOn ? fromLocalInput(starts) : null,
        expiresAt: expiresOn ? fromLocalInput(expires) : null,
        note: note.trim() || null,
        itemId: rows.includes('item') ? itemId || null : null,
        badgeIds: rows.includes('cosmetics') ? badgeIds : [],
        paintIds: rows.includes('cosmetics') ? paintIds : [],
        eventIds: rows.includes('events') ? eventIds : [],
        subscriptionDays: rows.includes('days') ? daysValue : null,
        requiresCheckout: checkout,
        skipCheckout: skipNow,
        ...(trial ? { autoRenew: renew } : {}),
        checkoutPriceId: checkout ? priceId.trim() : null,
      });
      dialog?.close();
    } catch (err) {
      problem = err instanceof Error ? err.message : String(err);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:this={dialog} bare class="cc-dialog" titleId="cc-title" busy={saving} guard={dirty} onsubmit={save}>
  <div class="body cc">
    <h2 class="ui-dialog-title cc-h" id="cc-title">New codes</h2>
    <div class="qs">
      <section class="fc" aria-labelledby="cc-code-h">
        <div class="fc-h">
          <h3 id="cc-code-h">Code</h3>
          <label class="ui-check tick"><input type="checkbox" bind:checked={own} onchange={(e) => reveal(e, 'cc-own-code')} />Use my own code</label>
        </div>
        <div class="fc-b">
          {#if !own}
            <div class="sub" transition:slide={fold()}>
              <div class="ln gen">
                <div class="ln">
                  <label class="cap" for="cc-len-range">Length</label>
                  <input id="cc-len-range" class="range" type="range" min={LENGTH_MIN} max={LENGTH_MAX} step="1" value={length} aria-describedby="cc-len-out" oninput={(e) => setLength(e.currentTarget.valueAsNumber)} />
                  <input id="cc-len" class="ui-input num" type="text" inputmode="numeric" autocomplete="off" aria-label="Characters" aria-describedby="cc-len-out" value={lenText} oninput={lenInput} onkeydown={lenKey} onblur={() => setLength(Number(lenText) || length)} />
                  <output class="h" id="cc-len-out">{length} characters · {codeBits(length, prefixNow.length)} random bits</output>
                </div>
                <button class="ui-btn secondary small" type="button" onclick={regenerate} aria-label="Regenerate the example"><Icon name="refresh" size={14} />Regenerate</button>
              </div>
              <span class="sr-only" role="status">{said}</span>
              <div class="ln">
                <label class="cap" for="cc-amount">How many</label>
                <input id="cc-amount" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={amount} aria-invalid={errors.amount ? 'true' : undefined} aria-describedby={errors.amount ? 'cc-amount-p' : undefined} />
                <Picks values={AMOUNT_PICKS.map((n) => ({ value: String(n), label: count(n) }))} current={String(num(amount))} set={(v) => (amount = v)} label="How many codes" />
              </div>
              {#if errors.amount}<p class="ui-error" id="cc-amount-p">{errors.amount}</p>{/if}
              <label class="ui-check"><input type="checkbox" bind:checked={prefixOn} onchange={(e) => { if (!lengthSet) setLength(defaultLength(e.currentTarget.checked ? prefix.trim().length : 0), false); reveal(e, 'cc-prefix'); }} />Start every code with a prefix</label>
              {#if prefixOn}
                <div class="ln" transition:slide={fold()}>
                  <input id="cc-prefix" class="ui-input mono pre" type="text" maxlength={PREFIX_MAX} autocapitalize="characters" autocomplete="off" spellcheck="false" aria-label="Prefix" placeholder="GIFT" value={prefix} oninput={typedPrefix} aria-invalid={errors.prefix ? 'true' : undefined} aria-describedby="cc-prefix-h" />
                  <span class="h" id="cc-prefix-h">Up to {PREFIX_MAX} letters or digits, counted in the length</span>
                </div>
                {#if errors.prefix}<p class="ui-error">{errors.prefix}</p>{/if}
              {/if}
            </div>
          {:else}
            <div class="sub" transition:slide={fold()}>
              <label class="sr-only" for="cc-own-code">Your code</label>
              <input id="cc-own-code" class="ui-input mono mine" type="text" autocomplete="off" autocapitalize="characters" spellcheck="false" maxlength={LENGTH_MAX + 4} placeholder="SPRING26" value={custom} oninput={typedCode}
                aria-invalid={ownCheck ? 'true' : undefined} aria-describedby="cc-own-check" />
              <p class="check" class:bad={!!ownCheck} id="cc-own-check" aria-live="polite">{ownCheck ?? (ownCount ? `${ownCount} ${ownCount === 1 ? 'character' : 'characters'}` : `${LENGTH_MIN} to ${LENGTH_MAX} letters and digits, one string`)}</p>
            </div>
          {/if}
        </div>
      </section>

      <GivesCard bind:rows bind:days bind:renew bind:skip bind:itemId bind:badgeIds bind:paintIds bind:eventIds bind:checkout bind:priceId {catalog} {itemChoices} {eventChoices} {canSkip} {errors} {trial} {skipNow} />

      <ValidCard bind:startsOn bind:starts bind:expiresOn bind:expires bind:expiryPick bind:uses bind:maxOn bind:maxUses bind:perOn bind:perAccount {errors} />

      <section class="fc" aria-labelledby="cc-staff-h">
        <div class="fc-h">
          <h3 id="cc-staff-h">For staff</h3>
          <span class="fact">Only staff see these · <span class="tab" class:over={note.trim().length > 500}>{count(note.trim().length)} / 500</span></span>
        </div>
        <div class="fc-b">
          <label class="sub">
            <span class="cap">Name</span>
            <input id="cc-name" class="ui-input" bind:value={name} maxlength="64" autocomplete="off" placeholder="Stream giveaway" aria-invalid={errors.name ? 'true' : undefined} />
          </label>
          {#if errors.name}<p class="ui-error">{errors.name}</p>{/if}
          <label class="sub">
            <span class="cap">Note</span>
            <input id="cc-note" class="ui-input" bind:value={note} maxlength="500" autocomplete="off" placeholder="Optional" aria-invalid={errors.note ? 'true' : undefined} />
          </label>
          {#if errors.note}<p class="ui-error">{errors.note}</p>{/if}
        </div>
      </section>
    </div>

    <div class="side">
      <div class="pv">
        <CodeTicket {own} {ticketCode} copyable={own && !!customCode(custom)} {many} hasDays={rows.includes('days')} daysBad={!daysValue || !!problems.days} {daysLine} {itemName} {eventNames}
          badges={pickedBadges} paints={pickedPaints} {from} {until} startsBad={!!errors.starts} expiresBad={!!errors.expires} {usesN} maxTotal={maxOn ? opt(maxUses) : null} oncopy={copyOwn} />
        <p class="sr-only" aria-live="polite">This creates: {spoken}</p>
      </div>
      <footer class="fa">
        {#if problem}<p class="ui-error fa-err" role="alert">{problem}</p>{/if}
        <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()} disabled={saving}>Cancel</button>
        <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Creating…' : own || num(amount) === 1 ? 'Create code' : 'Create codes'}</button>
      </footer>
    </div>
  </div>
</Dialog>

<style>
  :global(.cc-dialog.ui-dialog) { width: min(1080px, calc(100vw - 24px)); }
  /* Narrow: one column, the preview first, then the cards; the side's two parts become items of it so the
     buttons can stick to the foot of the dialog. */
  .body.cc { --ctl: var(--ctl-h); display: flex; flex-direction: column; gap: 12px; padding-bottom: 0; }
  .cc-h { order: 0; }
  .qs { display: grid; gap: 12px; min-width: 0; order: 2; }
  .side { display: contents; }
  .pv { display: grid; gap: 12px; min-width: 0; order: 1; }
  .fa { order: 3; margin: 0 -16px; }
  .fa .ui-btn.primary { flex: 1 1 auto; }
  .fa-err { flex-basis: 100%; margin: 0; }
  @media (min-width: 900px) {
    .body.cc { display: grid; grid-template-columns: minmax(0, 1fr) minmax(320px, 380px); align-items: start; column-gap: 20px; padding-bottom: 16px; }
    .cc-h { grid-column: 1 / -1; }
    .qs { grid-column: 1; grid-row: 2; }
    .side { grid-column: 2; grid-row: 2; display: grid; align-content: start; gap: 12px; position: sticky; top: 16px; }
    .fa { position: static; margin: 0; padding: 0; border: 0; background: none; }
    .fa .ui-btn.primary { flex: none; }
  }

  /* ---- cards */
  .fc { min-width: 0; margin: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .fc-h { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px; min-height: calc(var(--ctl-h) + 8px); padding: 0 12px; border-bottom: 1px solid var(--border); }
  .fc-h h3 { margin: 0; font-size: var(--t-small); font-weight: 600; line-height: 1.4; }
  .fact { font-size: var(--t-fine); color: var(--muted); }
  .fact .over { color: var(--red); }
  .tab { font-variant-numeric: tabular-nums; }
  .fc-b { display: grid; gap: 14px; padding: 12px; min-width: 0; }
  .sub { display: grid; align-content: start; gap: 6px; min-width: 0; }
  .cap { font-size: var(--text-label); font-weight: 700; letter-spacing: .06em; line-height: 1.4; text-transform: uppercase; color: var(--dim); }
  .ln { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-width: 0; }
  .gen { justify-content: space-between; gap: 8px 16px; }
  .h { margin: 0; font-size: var(--t-fine); line-height: 1.45; color: var(--muted); }
  .num { width: 88px; flex: none; font-variant-numeric: tabular-nums; }
  .mono { font-family: var(--font-mono); }
  .pre { width: 120px; flex: none; text-transform: uppercase; }
  .mine { max-width: 360px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase; }
  .check { margin: 0; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .check.bad { color: var(--red); }
  .range { width: 140px; height: var(--ctl-h); margin: 0; accent-color: var(--primary); cursor: pointer; }
  output.h { font-variant-numeric: tabular-nums; }
  .tick { min-height: 0; font-size: var(--t-small); }
  .ui-check { font-size: var(--t-small); min-height: 32px; }
  .ui-error { margin: 0; }
  /* The dialog's small buttons (the reward kinds, quick picks, Regenerate, Copy) share its fields' height and text size. */
  .body.cc :global(.ui-btn.small) { height: var(--ctl-h); font-size: var(--t-small); }
</style>
