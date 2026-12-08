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
  import { clampLength, codeBits, defaultLength, codeGroups, customCode, customProblem, daysProblem, daysText, exampleCode, LENGTH_DEFAULT, redeemLink, LENGTH_MAX, LENGTH_MIN, PREFIX_MAX, prefixProblem, RANDOM_MIN, renewalApplies } from '$lib/admin/shop-codes';
  import { zoneLabel } from '$lib/admin/zone';
  import { copy } from '$lib/clipboard.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Badge, Catalog, Paint } from '$lib/cosmetics/store.svelte';
  import { clean, count, toLocalInput } from '$lib/format';
  import { stillNow } from '$lib/media.svelte';
  import CosmeticsPick from '$lib/shop/CosmeticsPick.svelte';
  import { fromLocalInput, parseCount } from '$lib/shop/shop';
  import { notify } from '$lib/tool/notices.svelte';

  export type CreatorInput = Record<string, unknown>;
  type Props = {
    /** May skip the payment step (subscriptions.grant). */
    canSkip: boolean;
    /** Sends the input; throws the staff message on a mistake. */
    oncreate: (input: CreatorInput) => Promise<void>;
  };
  let { canSkip, oncreate }: Props = $props();

  type Kind = 'days' | 'cosmetics' | 'item' | 'events';
  const KINDS: { kind: Kind; label: string; icon: 'calendar' | 'palette' | 'shopping-bag' | 'ticket' }[] = [
    { kind: 'days', label: 'Subscription days', icon: 'calendar' },
    { kind: 'cosmetics', label: 'Badges and paints', icon: 'palette' },
    { kind: 'item', label: 'Shop item', icon: 'shopping-bag' },
    { kind: 'events', label: 'Event sets', icon: 'ticket' },
  ];
  const DAY_PICKS = [7, 30, 90];
  const AMOUNT_PICKS = [1, 10, 100, 1000];
  const USE_PICKS = [1, 10, 100];
  const EXPIRY = [
    { value: '1', label: '1 day' },
    { value: '7', label: '7 days' },
    { value: '30', label: '30 days' },
    { value: 'month', label: 'Month end' },
  ];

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

  // ---- gives
  const available = $derived(KINDS.filter((k) => !rows.includes(k.kind) && (k.kind !== 'item' || itemChoices.length) && (k.kind !== 'events' || eventChoices.length) && (k.kind !== 'cosmetics' || catalog)));
  async function addRow(kind: Kind) {
    rows = [...rows, kind];
    await tick();
    dialog?.element()?.querySelector<HTMLElement>(`[data-row="${kind}"] input, [data-row="${kind}"] select`)?.focus();
  }
  async function removeRow(kind: Kind) {
    rows = rows.filter((k) => k !== kind);
    if (kind === 'days') {
      days = '';
      skip = false;
      renew = true;
    }
    if (kind === 'item') itemId = '';
    if (kind === 'cosmetics') {
      badgeIds = [];
      paintIds = [];
    }
    if (kind === 'events') eventIds = [];
    await tick();
    dialog?.element()?.querySelector<HTMLElement>('.add button')?.focus();
  }
  const labelOf = (k: Kind) => KINDS.find((x) => x.kind === k)!.label;

  // ---- checks
  const num = parseCount;
  const opt = (s: string) => (s.trim() ? num(s) : null);
  const inRange = (v: number | null, lo: number, hi: number) => v === null || (v >= lo && v <= hi);
  const hasDays = $derived(rows.includes('days') && !!days.trim());
  const skipNow = $derived(canSkip && skip && !checkout && hasDays);
  const trial = $derived(renewalApplies(hasDays, skipNow, checkout));
  const daysValue = $derived(rows.includes('days') ? opt(days) : null);
  const problems = $derived({
    own: own ? customProblem(custom) : null,
    prefix: !own && prefixOn ? (prefix.trim() ? prefixProblem(prefix, length) : 'Type a prefix, or untick it.') : null,
    amount: !own && !(num(amount) >= 1 && num(amount) <= 1000) ? 'Enter between 1 and 1.000 codes.' : null,
    days: rows.includes('days') ? (days.trim() ? daysProblem(daysValue, skipNow) : 'Enter the days, or remove the row.') : null,
    item: rows.includes('item') && !itemId ? 'Pick a shop item, or remove the row.' : null,
    cosmetics: rows.includes('cosmetics') && badgeIds.length + paintIds.length === 0 ? 'Pick a badge or paint, or remove the row.' : null,
    events: rows.includes('events') && !eventIds.length ? 'Pick an event, or remove the row.' : null,
    gives: !rows.length ? 'Add what the code gives.' : null,
    price: checkout && !/^pri_[a-z0-9]{1,64}$/.test(priceId.trim()) ? 'Enter the Paddle price ID, like pri_01h…' : null,
    starts: startsOn ? (!starts ? 'Pick a start, or untick it.' : Date.parse(starts) < clock - 60_000 ? 'Choose a time from now on.' : null) : null,
    expires: expiresOn
      ? !expires
        ? 'Pick an expiry, or untick it.'
        : Date.parse(expires) <= clock || (startsOn && starts && Date.parse(expires) <= Date.parse(starts))
          ? 'Choose a time in the future and after the start.'
          : null
      : null,
    uses: !(num(uses) >= 1 && num(uses) <= 1_000_000) ? 'Enter between 1 and 1.000.000 uses.' : null,
    maxUses: maxOn && (!maxUses.trim() || Number.isNaN(opt(maxUses)) || !inRange(opt(maxUses), 1, 1_000_000)) ? 'Enter 1 to 1.000.000, or untick it.' : null,
    perAccount: perOn && (!perAccount.trim() || Number.isNaN(opt(perAccount)) || !inRange(opt(perAccount), 1, 1000)) ? 'Enter 1 to 1.000, or untick it.' : null,
    name: !name.trim() || name.trim().length > 64 ? 'Enter a name (1 to 64 characters).' : null,
    note: note.trim().length > 500 ? 'Keep the note to 500 characters.' : null,
  });
  const errors = $derived(tried ? problems : (Object.fromEntries(Object.keys(problems).map((k) => [k, null])) as typeof problems));
  // A typed code shows what can never be right at once, the rest after Create.
  const ownCheck = $derived(errors.own ?? (own ? customProblem(custom, true) : null));
  const ownCount = $derived(custom.trim().length);
  const dirty = $derived(!!(name || note || custom || prefix || rows.length || days || checkout || priceId || starts || expires || maxUses) || own || amount !== '1' || length !== LENGTH_DEFAULT || uses !== '1');

  // ---- dates
  function pickExpiry(v: string) {
    expiryPick = v;
    const from = startsOn && starts ? new Date(starts) : new Date();
    const d = new Date(from);
    if (v === 'month') {
      d.setMonth(d.getMonth() + 1, 0);
      d.setHours(23, 59, 0, 0);
    } else d.setDate(d.getDate() + Number(v));
    expires = toLocalInput(d);
  }
  /** A tick box that reveals a field: focuses the field once it shows. */
  async function reveal(e: Event, id: string) {
    if (!(e.currentTarget as HTMLInputElement).checked) return;
    await tick();
    document.getElementById(id)?.focus();
  }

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
  const fold = () => ({ duration: stillNow() ? 0 : 200 });

  // Where each mistake is shown, so the first one in the dialog's order (not the order of the
  // checks above) gets focus, also for the ones that carry no aria-invalid of their own.
  const FIELD_OF: Record<keyof typeof problems, string> = {
    own: '#cc-own-code',
    prefix: '#cc-prefix',
    amount: '#cc-amount',
    days: '#cc-days',
    item: '#cc-item',
    cosmetics: '[data-row="cosmetics"] input, [data-row="cosmetics"] button',
    events: '[data-row="events"] input',
    gives: '.add button',
    price: '#cc-price',
    starts: '#cc-starts',
    expires: '#cc-expires',
    uses: '#cc-uses',
    maxUses: '#cc-max',
    perAccount: '#cc-per',
    name: '#cc-name',
    note: '#cc-note',
  };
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

{#snippet picks(values: { value: string; label: string }[], current: string, set: (v: string) => void, label: string)}
  <span class="picks" role="group" aria-label={label}>
    {#each values as p (p.value)}
      <button class="ui-btn secondary small pick" type="button" aria-pressed={current === p.value} onclick={() => set(p.value)}>{p.label}</button>
    {/each}
  </span>
{/snippet}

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
                {@render picks(AMOUNT_PICKS.map((n) => ({ value: String(n), label: count(n) })), String(num(amount)), (v) => (amount = v), 'How many codes')}
              </div>
              {#if errors.amount}<p class="ui-error" role="alert" id="cc-amount-p">{errors.amount}</p>{/if}
              <label class="ui-check"><input type="checkbox" bind:checked={prefixOn} onchange={(e) => { if (!lengthSet) setLength(defaultLength(e.currentTarget.checked ? prefix.trim().length : 0), false); reveal(e, 'cc-prefix'); }} />Start every code with a prefix</label>
              {#if prefixOn}
                <div class="ln" transition:slide={fold()}>
                  <input id="cc-prefix" class="ui-input mono pre" type="text" maxlength={PREFIX_MAX} autocapitalize="characters" autocomplete="off" spellcheck="false" aria-label="Prefix" placeholder="GIFT" value={prefix} oninput={typedPrefix} aria-invalid={errors.prefix ? 'true' : undefined} aria-describedby="cc-prefix-h" />
                  <span class="h" id="cc-prefix-h">Up to {PREFIX_MAX} letters or digits, counted in the length</span>
                </div>
                {#if errors.prefix}<p class="ui-error" role="alert">{errors.prefix}</p>{/if}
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

      <section class="fc" aria-labelledby="cc-gives-h">
        <div class="fc-h">
          <h3 id="cc-gives-h">Gives</h3>
          <span class="fact">{rows.length ? `${rows.length} of ${KINDS.length} kinds` : 'Nothing yet'}</span>
        </div>
        <div class="fc-b gives">
          {#each rows as kind (kind)}
            <div class="rw" data-row={kind} role="group" aria-label={labelOf(kind)} transition:slide={fold()}>
              <div class="rw-h">
                <span class="cap">{labelOf(kind)}</span>
                <IconButton label="Remove {labelOf(kind).toLowerCase()}" icon="x" size="s" onclick={() => removeRow(kind)} />
              </div>
              {#if kind === 'days'}
                <div class="ln">
                  <input id="cc-days" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={days} aria-label="Days of subscription" aria-invalid={errors.days ? 'true' : undefined} aria-describedby="cc-days-h" />
                  <span class="unit">days</span>
                  {@render picks(DAY_PICKS.map((n) => ({ value: String(n), label: daysText(n) })), days.trim(), (v) => (days = v), 'Quick picks')}
                </div>
                {#if errors.days}<p class="ui-error" role="alert">{errors.days}</p>{/if}
                <p class="h" id="cc-days-h">{checkout ? 'Given when Paddle confirms the checkout.' : skipNow ? 'Given at once, with no checkout and no renewal.' : 'Added after a running subscription. Redeeming opens a 0$ Polar checkout (a free trial).'}</p>
                {#if trial}
                  <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" bind:checked={renew} />Auto-renew after the trial</label>
                {/if}
                {#if canSkip}
                  <label class="ui-check"><input type="checkbox" bind:checked={skip} disabled={checkout || !days.trim()} />Skip the payment step</label>
                {/if}
              {:else if kind === 'cosmetics' && catalog}
                <CosmeticsPick badges={[...catalog.badges.values()]} paints={[...catalog.paints.values()]} bind:badgeIds bind:paintIds error={errors.cosmetics} />
              {:else if kind === 'item'}
                <select id="cc-item" class="ui-input" bind:value={itemId} aria-label="Shop item" aria-invalid={errors.item ? 'true' : undefined}>
                  <option value="">Pick a shop item</option>
                  {#each itemChoices as i (i.id)}<option value={i.id}>{clean(i.name)}</option>{/each}
                </select>
                {#if errors.item}<p class="ui-error" role="alert">{errors.item}</p>{/if}
              {:else if kind === 'events'}
                <div class="evs" role="group" aria-label="Events">
                  {#each eventChoices as ev (ev.id)}
                    <label class="ui-check"><input type="checkbox" value={ev.id} checked={eventIds.includes(ev.id)} onchange={(e) => (eventIds = e.currentTarget.checked ? [...eventIds, ev.id] : eventIds.filter((x) => x !== ev.id))} /><bdi>{clean(ev.title)}</bdi></label>
                  {/each}
                </div>
                <p class="h">Each gives its set, badges and paints.</p>
                {#if errors.events}<p class="ui-error" role="alert">{errors.events}</p>{/if}
              {/if}
            </div>
          {/each}
          {#if available.length}
            <div class="add" role="group" aria-label="Add reward">
              {#each available as k (k.kind)}
                <button class="ui-btn secondary small" type="button" onclick={() => addRow(k.kind)}><Icon name="plus" size={14} />{k.label}</button>
              {/each}
            </div>
          {/if}
          {#if errors.gives}<p class="ui-error" role="alert">{errors.gives}</p>{/if}
          <div class="gate">
            <label class="ui-check"><input type="checkbox" bind:checked={checkout} onchange={(e) => reveal(e, 'cc-price')} />Redeeming goes through a Paddle checkout first</label>
            {#if checkout}
              <div class="sub" transition:slide={fold()}>
                <input id="cc-price" class="ui-input mono price" bind:value={priceId} maxlength="68" autocomplete="off" spellcheck="false" placeholder="pri_01h…" aria-label="Paddle price" aria-invalid={errors.price ? 'true' : undefined} />
                {#if errors.price}<p class="ui-error" role="alert">{errors.price}</p>{/if}
                <p class="h">The person enters payment details in Paddle’s checkout first; the code gives its rewards once Paddle confirms it. A use is held for an hour while it is open.</p>
              </div>
            {/if}
          </div>
        </div>
      </section>

      <section class="fc" aria-labelledby="cc-valid-h">
        <div class="fc-h">
          <h3 id="cc-valid-h">Valid</h3>
          <span class="fact" id="cc-zone">{zoneLabel()}</span>
        </div>
        <div class="fc-b">
          <div class="sub">
            <label class="ui-check"><input type="checkbox" bind:checked={startsOn} onchange={(e) => reveal(e, 'cc-starts')} />Starts later</label>
            {#if startsOn}
              <div class="ln" transition:slide={fold()}>
                <input id="cc-starts" class="ui-input when" type="datetime-local" bind:value={starts} aria-label="Starts" aria-describedby="cc-zone" aria-invalid={errors.starts ? 'true' : undefined} />
              </div>
              {#if errors.starts}<p class="ui-error" role="alert">{errors.starts}</p>{/if}
            {/if}
          </div>
          <div class="sub">
            <label class="ui-check"><input type="checkbox" bind:checked={expiresOn} onchange={(e) => reveal(e, 'cc-expires')} />Expires</label>
            {#if expiresOn}
              <div class="ln" transition:slide={fold()}>
                <input id="cc-expires" class="ui-input when" type="datetime-local" bind:value={expires} oninput={() => (expiryPick = '')} aria-label="Expires" aria-describedby="cc-zone" aria-invalid={errors.expires ? 'true' : undefined} />
                {@render picks(EXPIRY, expiryPick, pickExpiry, 'Expire after')}
              </div>
              {#if errors.expires}<p class="ui-error" role="alert">{errors.expires}</p>{/if}
            {/if}
          </div>
          <div class="sub">
            <span class="cap" id="cc-uses-l">Uses per code</span>
            <div class="ln">
              <input id="cc-uses" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={uses} aria-labelledby="cc-uses-l" aria-describedby="cc-uses-h" aria-invalid={errors.uses ? 'true' : undefined} />
              {@render picks(USE_PICKS.map((n) => ({ value: String(n), label: count(n) })), String(num(uses)), (v) => (uses = v), 'Uses per code')}
            </div>
            <p class="h" id="cc-uses-h">Each account can redeem a code once.</p>
            {#if errors.uses}<p class="ui-error" role="alert">{errors.uses}</p>{/if}
          </div>
          <div class="sub">
            <label class="ui-check"><input type="checkbox" bind:checked={maxOn} onchange={(e) => reveal(e, 'cc-max')} />Limit uses over all codes to</label>
            {#if maxOn}
              <div class="ln" transition:slide={fold()}>
                <input id="cc-max" class="ui-input num" inputmode="numeric" autocomplete="off" placeholder="50" bind:value={maxUses} aria-label="Total uses" aria-invalid={errors.maxUses ? 'true' : undefined} />
                <span class="unit">uses</span>
              </div>
              {#if errors.maxUses}<p class="ui-error" role="alert">{errors.maxUses}</p>{/if}
            {/if}
          </div>
          <div class="sub">
            <label class="ui-check"><input type="checkbox" bind:checked={perOn} onchange={(e) => reveal(e, 'cc-per')} />Limit codes per account to</label>
            {#if perOn}
              <div class="ln" transition:slide={fold()}>
                <input id="cc-per" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={perAccount} aria-label="Codes per account" aria-invalid={errors.perAccount ? 'true' : undefined} />
                <span class="unit">{num(perAccount) === 1 ? 'code' : 'codes'} of this batch</span>
              </div>
              {#if errors.perAccount}<p class="ui-error" role="alert">{errors.perAccount}</p>{/if}
            {/if}
          </div>
        </div>
      </section>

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
          {#if errors.name}<p class="ui-error" role="alert">{errors.name}</p>{/if}
          <label class="sub">
            <span class="cap">Note</span>
            <input id="cc-note" class="ui-input" bind:value={note} maxlength="500" autocomplete="off" placeholder="Optional" aria-invalid={errors.note ? 'true' : undefined} />
          </label>
          {#if errors.note}<p class="ui-error" role="alert">{errors.note}</p>{/if}
        </div>
      </section>
    </div>

    <div class="side">
      <div class="pv">
        <div class="tk">
          <div class="tk-top">
            <div class="tk-brand" aria-hidden="true">
              <Mark size={18} />
              <span>cyex.tv</span>
              <span class="tk-state">Redeem code</span>
            </div>
            <div class="tk-row">
              <p class="tk-code" class:empty={own && !ticketCode} aria-hidden="true">
                {#if ticketCode}{#each own ? [ticketCode] : codeGroups(ticketCode) as g, i (i)}<span>{g}</span>{/each}{:else}Your code{/if}
              </p>
              {#if own && customCode(custom)}
                <span class="tk-copy">
                  <button class="ui-btn secondary small" type="button" onclick={() => copyOwn()}><Icon name="copy" size={14} />Copy</button>
                  <button class="ui-btn secondary small" type="button" onclick={() => copyOwn(true)}><Icon name="link" size={14} />Copy link</button>
                </span>
              {/if}
            </div>
            {#if !own}<p class="tk-note">{many ? `Example of ${count(many)} codes like this` : 'Example'} · made when you create {many ? 'them' : 'it'}</p>{/if}
          </div>
          <div class="tk-cut" aria-hidden="true"></div>
          <ul class="tk-gives" aria-hidden="true">
            {#if rows.includes('days')}
              <li><span class="art"><Icon name="calendar" size={18} /></span><span class="tk-nm"><span class="n">cyex.tv subscription</span><span class="k" class:bad={!daysValue || !!problems.days}>{daysLine}</span></span></li>
            {/if}
            {#if itemName}
              <li><span class="art"><Icon name="shopping-bag" size={18} /></span><span class="tk-nm"><span class="n"><bdi>{clean(itemName)}</bdi></span><span class="k">Shop item, everything in it</span></span></li>
            {/if}
            {#each eventNames as t (t)}
              <li><span class="art"><Icon name="ticket" size={18} /></span><span class="tk-nm"><span class="n"><bdi>{clean(t)}</bdi></span><span class="k">Event set, with its badges and paints</span></span></li>
            {/each}
            {#each pickedBadges as b (b.id)}
              <li><span class="art"><BadgeIcon badge={b} size={24} /></span><span class="tk-nm"><span class="n"><bdi>{clean(b.name)}</bdi></span><span class="k">Badge, yours for good</span></span></li>
            {/each}
            {#each pickedPaints as p (p.id)}
              <li><span class="art"><Icon name="palette" size={18} /></span><span class="tk-nm"><span class="n"><PaintedName name={p.name} paint={p} /></span><span class="k">Paint, yours for good</span></span></li>
            {/each}
            {#if !rows.includes('days') && !itemName && !eventNames.length && !pickedBadges.length && !pickedPaints.length}
              <li class="tk-none">No reward chosen yet</li>
            {/if}
          </ul>
          <dl class="tk-facts" aria-hidden="true">
            <div>
              <dt>From</dt>
              {#if errors.starts}<dd class="bad">To fix</dd>{:else if from}<dd>{from.day}<small>{from.time}</small></dd>{:else}<dd>Now<small>once created</small></dd>{/if}
            </div>
            <div>
              <dt>Until</dt>
              {#if errors.expires}<dd class="bad">To fix</dd>{:else if until}<dd>{until.day}<small>{until.time}</small></dd>{:else}<dd>Never<small>no expiry</small></dd>{/if}
            </div>
            <div>
              <dt>Uses</dt>
              {#if !(usesN >= 1)}<dd class="bad">To fix</dd>{:else}<dd>{count(usesN)}<small>{maxOn && opt(maxUses) ? `per code, ${count(opt(maxUses) ?? 0)} in all` : usesN === 1 ? 'one redeem' : 'per code'}</small></dd>{/if}
            </div>
          </dl>
          <div class="tk-foot" aria-hidden="true">
            <span>{redeemLink('').replace(/^https?:\/\//, '').replace(/\?.*$/, '')}</span>
            <span>{zoneLabel()}</span>
          </div>
        </div>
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
  .unit { font-size: var(--t-small); color: var(--muted); }
  .num { width: 88px; flex: none; font-variant-numeric: tabular-nums; }
  .mono { font-family: var(--font-mono); }
  .pre { width: 120px; flex: none; text-transform: uppercase; }
  .price { max-width: 320px; }
  .when { width: auto; flex: 0 1 240px; }
  .mine { max-width: 360px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase; }
  .check { margin: 0; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .check.bad { color: var(--red); }
  .range { width: 140px; height: var(--ctl-h); margin: 0; accent-color: var(--primary); cursor: pointer; }
  output.h { font-variant-numeric: tabular-nums; }
  .tick { min-height: 0; font-size: var(--t-small); }
  .ui-check { font-size: var(--t-small); min-height: 32px; }
  .ui-error { margin: 0; }
  .picks { display: flex; flex-wrap: wrap; gap: 4px; }
  .pick { min-width: 0; padding: 0 10px; font-variant-numeric: tabular-nums; }
  .pick[aria-pressed='true'] { color: var(--accent-text); background: var(--accent-dim); border-color: var(--accent-border); }
  .gives { gap: 0; }
  .rw { display: grid; gap: 8px; padding: 0 0 12px; margin-bottom: 12px; border-bottom: 1px solid var(--border); min-width: 0; }
  .rw-h { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .add { display: flex; flex-wrap: wrap; gap: 6px; }
  /* The dialog's small buttons (the reward kinds, quick picks, Regenerate, Copy) share its fields' height and text size. */
  .body.cc .ui-btn.small { height: var(--ctl-h); font-size: var(--t-small); }
  .gives > .ui-error { margin-top: 8px; }
  .gate { display: grid; gap: 6px; margin-top: 12px; padding-top: 8px; border-top: 1px solid var(--border); }
  .evs { display: grid; gap: 2px; }

  /* ---- the ticket: the code as it will be shared. The notches are drawn inside its border. */
  .tk { --notch: 8px; position: relative; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface); font-size: var(--t-small); }
  .tk-top { display: grid; gap: 12px; padding: 16px 16px 20px; }
  .tk-brand { display: flex; align-items: center; gap: 8px; font-weight: 600; }
  .tk-state { margin-left: auto; font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .tk-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-width: 0; }
  .tk-code { min-width: 0; display: flex; flex-wrap: wrap; gap: 0 .6ch; margin: 0; font-family: var(--font-mono); font-size: clamp(24px, 3vw, 30px); font-weight: 600; letter-spacing: .06em; line-height: 1.15; overflow-wrap: anywhere; }
  .tk-code.empty { color: var(--muted); font-family: var(--font-ui, inherit); font-weight: 400; letter-spacing: 0; }
  .tk-copy { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 6px; }
  .tk-note { margin: -4px 0 0; font-size: var(--t-fine); color: var(--muted); }
  .tk-cut { position: relative; height: 0; margin: 0 calc(var(--notch) + 8px); border-top: 1px dashed var(--border-strong); }
  .tk-cut::before, .tk-cut::after { content: ''; position: absolute; top: calc(-1 * var(--notch) - 1px); width: var(--notch); height: calc(2 * var(--notch)); border: 1px solid var(--border-strong); background: var(--elevated); }
  .tk-cut::before { left: calc(-1 * var(--notch) - 8px - 1px); border-left: 0; border-radius: 0 var(--notch) var(--notch) 0; }
  .tk-cut::after { right: calc(-1 * var(--notch) - 8px - 1px); border-right: 0; border-radius: var(--notch) 0 0 var(--notch); }
  .tk-gives { display: grid; gap: 12px; margin: 0; padding: 20px 16px 16px; list-style: none; }
  .tk-gives li { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .art { display: grid; place-items: center; flex: none; width: 32px; height: 32px; border: 1px solid var(--border); border-radius: var(--radius); color: var(--muted); }
  .tk-nm { display: grid; min-width: 0; line-height: 1.3; }
  .tk-nm .n { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tk-nm .k { font-size: var(--t-fine); color: var(--muted); }
  .tk-none { color: var(--muted); }
  .tk-facts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin: 0; padding: 0 16px 16px; }
  .tk-facts div { display: grid; align-content: start; gap: 2px; min-width: 0; }
  .tk-facts dt { font-size: var(--text-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .tk-facts dd { display: grid; margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; }
  .tk-facts small { font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .tk .bad { color: var(--red); }
  .tk-foot { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 12px; padding: 8px 16px; border-top: 1px solid var(--border); font-size: var(--t-fine); color: var(--muted); }
</style>
