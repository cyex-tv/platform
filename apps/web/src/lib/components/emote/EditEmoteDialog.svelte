<script lang="ts">
  // The Edit emote pop-up on the emote page (ADR 0039). Three parts, each only for who may use it:
  //   Details   the owner, account editors with Manage and staff with emotes.edit_any: name, tags,
  //             zero-width and private, saved with updateEmote;
  //   Seasonal  the same people (ADR 0063): say this emote is a season's version of another emote
  //             (season and original), sent for review with suggestSeasonalVersion. Off, with the
  //             API's reason, when seasonalPermit says no;
  //   Approvals staff with emotes.review (public listing) and emotes.review_personal (personal
  //             use): Approve or Deny each, a denial with a reason (reviewApprovals, onlyPending
  //             false so a decision already made can change);
  //   Transfer  staff with emotes.transfer: search an account by name or paste its profile link,
  //             pick it, confirm. Accounts show with their logins, since several can go by one name.
  //             The API checks every permission again; its message is shown.
  //   <EditEmoteDialog bind:this={dlg} emote={e} canEdit />      dlg.open()
  import { invalidateAll } from '$app/navigation';
  import { gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import TagInput from '$lib/components/TagInput.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean, iso } from '$lib/format';
  import type { ApprovalDecision, ApprovalState } from '$lib/gql/graphql';
  import { ACCOUNT_PROFILE, EMOTE_REVIEW_APPROVALS, SEARCH_ACCOUNTS, TRANSFER_EMOTE, UPDATE_EMOTE } from '$lib/queries';
  import { TAG_MAX, cleanTag, tagsProblem } from '$lib/rules';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { TOO_WIDE_FOR_PERSONAL, tooWideForPersonal } from '$lib/admin/queue';
  import { seenInput, seenOf } from '$lib/admin/review/seen';
  import { accountIdFromLink, approvalWord, approvalTone, type Approvals } from './approvals';
  import type { PageEmote } from './emote-page';
  import LimitNote from '$lib/components/LimitNote.svelte';
  import { loginsLine, type Person } from '$lib/components/user-filter';
  import EmotePicker, { type PickedEmote } from '$lib/components/EmotePicker.svelte';
  import { SEASONAL_PERMIT, SEASONS, SUGGEST_SEASONAL_VERSION } from '$lib/queries';
  import { permitReason, seasonalProblem, type Season, type SeasonalPermit } from './seasonal.svelte';

  type Props = { emote: PageEmote; canEdit: boolean };
  let { emote, canEdit }: Props = $props();

  let dialog: Dialog;
  export function open() {
    fill();
    dialog.open();
    if (canEdit) loadSeasonal();
  }

  const uid = $props.id();
  const canListing = $derived(can('emotes.review'));
  const canPersonal = $derived(can('emotes.review_personal'));
  const canTransfer = $derived(can('emotes.transfer'));

  // Details.
  let name = $state('');
  let tags = $state<string[]>([]);
  let zeroWidth = $state(false);
  let isPrivate = $state(false);
  let saving = $state(false);
  let saveError = $state('');
  // Only a changed name is held to the live rules (a switched-off script blocks new names only).
  const nameError = $derived(name.trim() === emote.name ? null : liveNameProblem(name));
  const tagError = $derived(tagsProblem(tags));
  const changed = $derived(
    name.trim() !== emote.name ||
      [...tags].sort().join(',') !== [...emote.tags].sort().join(',') ||
      zeroWidth !== emote.flags.zeroWidth ||
      isPrivate !== emote.flags.private,
  );
  function fill() {
    name = emote.name;
    tags = [...emote.tags];
    zeroWidth = emote.flags.zeroWidth;
    isPrivate = emote.flags.private;
    saveError = '';
    approvalError = '';
    approvalStale = false;
    asking = null;
    reason = '';
    picked = null;
    confirming = false;
    transferError = '';
    original = null;
    originalQuery = '';
    seasonalError = '';
  }

  const message = (e: unknown) => (e instanceof Error && e.message ? e.message : 'Something went wrong. Try again.');

  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    if (saving || nameError || tagError || !changed) return;
    saving = true;
    saveError = '';
    try {
      await gql(UPDATE_EMOTE, { id: emote.id, input: { name: name.trim(), tags, zeroWidth, private: isPrivate } });
      notify('Saved.');
      await invalidateAll();
    } catch (e) {
      saveError = message(e);
    } finally {
      saving = false;
    }
  }

  // Seasonal: the permit and the seasons, asked once per page.
  let permit = $state<SeasonalPermit | null>(null);
  let seasons = $state<Season[]>([]);
  let seasonsLoaded = $state(false);
  let seasonKey = $state('');
  let original = $state<PickedEmote | null>(null);
  let originalQuery = $state('');
  let sendingSeasonal = $state(false);
  let seasonalError = $state('');
  let seasonalLoadFailed = $state(false);
  const permitWhy = $derived(permitReason(permit));
  const seasonName = $derived(seasons.find((x) => x.key === seasonKey)?.name ?? 'seasonal');
  function loadSeasonal() {
    seasonalLoadFailed = false;
    const failed = () => (seasonalLoadFailed = true);
    if (!permit) void gql(SEASONAL_PERMIT, {}).then((r) => (permit = r.seasonalPermit), failed);
    if (!seasonsLoaded)
      void gql(SEASONS, {}).then((r) => {
        seasons = r.seasons.filter((x) => !x.retired);
        seasonsLoaded = true;
        if (!seasons.some((x) => x.key === seasonKey)) seasonKey = seasons[0]?.key ?? '';
      }, failed);
  }
  async function sendSeasonal(ev: SubmitEvent) {
    ev.preventDefault();
    if (sendingSeasonal || !original || !seasonKey) return;
    sendingSeasonal = true;
    seasonalError = '';
    try {
      await gql(SUGGEST_SEASONAL_VERSION, { input: { season: seasonKey, versionId: emote.id, originalId: original.id } });
      notify(`Sent for review. ${iso(emote.name)} shows up as the ${seasonName} version of ${iso(original.name)} once a moderator approves the link.`);
      original = null;
      originalQuery = '';
    } catch (e) {
      seasonalError = seasonalProblem(e);
    } finally {
      sendingSeasonal = false;
    }
  }

  // Approvals.
  type Part = 'publicListing' | 'personalUse';
  const current = $derived<Approvals>(emote.approvals ?? { publicListing: 'PENDING', personalUse: 'PENDING' });
  let busyPart = $state<Part | null>(null);
  let asking = $state<Part | null>(null);
  let reason = $state('');
  let approvalError = $state('');
  /** The emote isn't what this page shows any more (renamed meanwhile): it is read again before anything is decided. */
  let approvalStale = $state(false);

  async function decide(part: Part, decision: ApprovalDecision) {
    if (busyPart) return;
    if (decision === 'DENY' && !reason.trim()) return;
    busyPart = part;
    approvalError = '';
    approvalStale = false;
    try {
      const r = await gql(EMOTE_REVIEW_APPROVALS, {
        ids: [emote.id],
        input: { [part]: decision, reason: decision === 'DENY' ? reason.trim() : undefined, onlyPending: false },
        seen: [seenInput(seenOf(emote))],
      });
      const refused = r.reviewApprovals.failed[0];
      if (refused) {
        approvalStale = refused.code === 'not_pending';
        throw new Error(refused.message);
      }
      notify(`${part === 'publicListing' ? 'Public listing' : 'Personal use'} ${decision === 'APPROVE' ? 'approved' : 'denied'}.`);
      asking = null;
      reason = '';
      await invalidateAll();
    } catch (e) {
      approvalError = message(e);
    } finally {
      busyPart = null;
    }
  }
  async function reread() {
    approvalError = '';
    approvalStale = false;
    await invalidateAll();
  }
  const wide = $derived(tooWideForPersonal(emote));
  const rows = $derived<{ part: Part; label: string; show: boolean; state: ApprovalState }[]>([
    { part: 'publicListing', label: 'Public listing', show: canListing, state: current.publicListing },
    { part: 'personalUse', label: 'Personal use', show: canPersonal, state: current.personalUse },
  ]);

  // Transfer.
  let query = $state('');
  let results = $state<Person[] | null>(null);
  let searching = $state(false);
  let picked = $state<Person | null>(null);
  let confirming = $state(false);
  let transferring = $state(false);
  let transferError = $state('');

  async function find(ev: SubmitEvent) {
    ev.preventDefault();
    const text = query.trim();
    if (!text || searching) return;
    searching = true;
    transferError = '';
    picked = null;
    confirming = false;
    try {
      const id = accountIdFromLink(text);
      if (id) {
        const p = (await gql(ACCOUNT_PROFILE, { accountId: id })).accountProfile;
        results = p ? [p] : [];
      } else {
        results = (await gql(SEARCH_ACCOUNTS, { query: text, page: 1, perPage: 8 })).searchAccounts.items;
      }
    } catch (e) {
      results = null;
      transferError = message(e);
    } finally {
      searching = false;
    }
  }

  /** "nora (nora_byte on Twitch)": the name and the first login. */
  const named = (p: Person) => `${iso(p.account.displayName)}${p.identities.length ? ` (${loginsLine(p.identities.slice(0, 1))})` : ''}`;

  async function transfer() {
    if (!picked || transferring) return;
    transferring = true;
    transferError = '';
    try {
      await gql(TRANSFER_EMOTE, { id: emote.id, toAccountId: picked.account.id });
      notify(`${iso(emote.name)} now belongs to ${named(picked)}.`);
      dialog.close();
      await invalidateAll();
    } catch (e) {
      transferError = message(e);
      confirming = false;
    } finally {
      transferring = false;
    }
  }
  const busy = $derived(saving || busyPart !== null || transferring || sendingSeasonal);
</script>

<Dialog bind:this={dialog} title="Edit emote" titleId="{uid}-title" wide {busy} guard={changed || !!original} class="edit-emote">
  <div class="parts">
    {#if canEdit}
      <form class="part" onsubmit={save} novalidate aria-label="Details">
        <h3 class="lbl">Details</h3>
        <label class="field" for="{uid}-name">
          <span class="k">Name</span>
          <input id="{uid}-name" class="ui-input" bind:value={name} maxlength="100" spellcheck="false" autocomplete="off" aria-invalid={nameError ? 'true' : undefined} />
        </label>
        {#if nameError}<p class="ui-error">{nameError}</p>{:else}<LimitNote value={name} max={100} />{/if}
        <div class="field">
          <span class="k">Tags</span>
          <TagInput label="Tags" {tags} onchange={(t) => (tags = t)} max={TAG_MAX} clean={cleanTag} placeholder="cat, dance" id="{uid}-tags" disabled={saving} />
        </div>
        {#if tagError}<p class="ui-error">{tagError}</p>{/if}
        <label class="check"><input type="checkbox" bind:checked={zeroWidth} disabled={saving} /><span><strong>Zero-width</strong><span class="hint">Drawn over the emote before it, like a hat or rain.</span></span></label>
        <label class="check"><input type="checkbox" bind:checked={isPrivate} disabled={saving} /><span><strong>Private</strong><span class="hint">Only for your own channel: nobody else can find it or add it to their sets.</span></span></label>
        <p class="hint">Public listing is decided during review. Renaming or retagging sends the emote back to review.</p>
        {#if saveError}<p class="ui-error" role="alert">{saveError}</p>{/if}
        <div><button class="ui-btn primary" type="submit" disabled={saving || !changed || !!nameError || !!tagError}>{saving ? 'Saving…' : 'Save'}</button></div>
      </form>
    {/if}

    {#if canEdit}
      <form class="part" onsubmit={sendSeasonal} novalidate aria-label="Seasonal version" data-testid="edit-seasonal">
        <h3 class="lbl">Seasonal version</h3>
        <p class="hint">Is this a holiday version of an emote already on cyex.tv? Pick the season and the original. A moderator reviews the link before it shows.</p>
        {#if permitWhy}
          <p class="hint" role="status" data-testid="edit-seasonal-refused">{permitWhy}</p>
        {:else if permit && seasons.length}
          <label class="field" for="{uid}-season">
            <span class="k">Season</span>
            <select id="{uid}-season" class="ui-input" bind:value={seasonKey} disabled={sendingSeasonal}>
              {#each seasons as x (x.id)}<option value={x.key}>{x.name}</option>{/each}
            </select>
          </label>
          <EmotePicker bind:value={original} bind:query={originalQuery} label="Original" placeholder="Name, ID, or link" exclude={[emote.id]} disabled={sendingSeasonal} />
          {#if seasonalError}<p class="ui-error" role="alert">{seasonalError}</p>{/if}
          <div><button class="ui-btn secondary" type="submit" disabled={sendingSeasonal || !original || !seasonKey}>{sendingSeasonal ? 'Sending…' : 'Send for review'}</button></div>
        {:else if seasonalLoadFailed}
          <p class="hint" role="status">Couldn’t load the seasons. <button class="ui-btn ghost small" type="button" onclick={loadSeasonal}>Try again</button></p>
        {:else if permit && seasonsLoaded}
          <p class="hint" role="status">No seasons take versions right now.</p>
        {:else}
          <p class="hint" role="status">Loading seasons…</p>
        {/if}
      </form>
    {/if}

    {#if canListing || canPersonal}
      <section class="part" aria-label="Approvals">
        <h3 class="lbl">Approvals</h3>
        <ul class="rows">
          {#each rows.filter((r) => r.show) as r (r.part)}
            <li class="arow" data-part={r.part}>
              <div class="line">
                <span class="k">{r.label}</span>
                <span class="state {approvalTone(r.state)}">{#if r.state === 'APPROVED'}<Icon name="check" size={12} stroke={2.4} />{/if}{approvalWord(r.state)}</span>
                <span class="btns">
                  <button class="ui-btn secondary" type="button" disabled={busyPart !== null || r.state === 'APPROVED' || (r.part === 'personalUse' && wide)} title={r.part === 'personalUse' && wide ? TOO_WIDE_FOR_PERSONAL : undefined} aria-describedby={r.part === 'personalUse' && wide ? `${uid}-wide` : undefined} onclick={() => decide(r.part, 'APPROVE')}>
                    {busyPart === r.part && asking !== r.part ? 'Approving…' : 'Approve'}
                  </button>
                  <button class="ui-btn danger" type="button" disabled={busyPart !== null || r.state === 'DENIED'} aria-expanded={asking === r.part}
                    onclick={() => { asking = asking === r.part ? null : r.part; reason = ''; }}>Deny</button>
                </span>
              </div>
              {#if r.part === 'personalUse' && wide && r.state !== 'APPROVED'}<p class="ui-hint" id="{uid}-wide">{TOO_WIDE_FOR_PERSONAL}</p>{/if}
              {#if asking === r.part}
                <div class="deny">
                  <label class="k" for="{uid}-reason-{r.part}">Reason (visible to the owner)</label>
                  <textarea id="{uid}-reason-{r.part}" class="ui-input" rows="2" maxlength="500" bind:value={reason}></textarea>
                  <div class="btns">
                    <button class="ui-btn danger" type="button" disabled={busyPart !== null || !reason.trim()} onclick={() => decide(r.part, 'DENY')}>{busyPart === r.part ? 'Denying…' : 'Confirm deny'}</button>
                    <button class="ui-btn ghost" type="button" onclick={() => (asking = null)}>Cancel</button>
                  </div>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
        {#if approvalError}<p class="ui-error" role="alert">{approvalError}</p>{/if}
        {#if approvalStale}<div class="btns"><button class="ui-btn secondary" type="button" onclick={reread}>Reload it</button></div>{/if}
      </section>
    {/if}

    {#if canTransfer}
      <section class="part" aria-label="Transfer ownership">
        <h3 class="lbl">Transfer ownership</h3>
        <form class="find" onsubmit={find} role="search">
          <input class="ui-input" type="search" bind:value={query} placeholder="Name or profile link…" aria-label="Find an account by name or profile link" autocomplete="off" spellcheck="false" />
          <button class="ui-btn secondary" type="submit" disabled={searching || !query.trim()}>{searching ? 'Searching…' : 'Search'}</button>
        </form>
        {#if results}
          {#if results.length === 0}
            <p class="hint">No account found.</p>
          {:else}
            <ul class="rows" aria-label="Accounts found">
              {#each results as p (p.account.id)}
                {@const on = picked?.account.id === p.account.id}
                <li>
                  <button type="button" class="pick" aria-pressed={on} onclick={() => { picked = p; confirming = false; }}>
                    <Avatar src={p.account.avatar} name={p.account.displayName} size={24} tone="tool" />
                    <span class="who"><bdi>{clean(p.account.displayName)}</bdi> <span class="login">{loginsLine(p.identities)}</span></span>{#if on}<Icon name="check" size={14} />{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
        {#if picked}
          <div class="btns">
            {#if confirming}
              <button class="ui-btn danger to" type="button" disabled={transferring} onclick={transfer}>{transferring ? 'Transferring…' : `Confirm transfer to ${named(picked)}`}</button>
              <button class="ui-btn ghost" type="button" onclick={() => (confirming = false)}>Cancel</button>
            {:else}
              <button class="ui-btn secondary to" type="button" onclick={() => (confirming = true)}>Transfer to {named(picked)}</button>
            {/if}
          </div>
        {/if}
        {#if transferError}<p class="ui-error" role="alert">{transferError}</p>{/if}
      </section>
    {/if}
  </div>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => dialog.close()}>Close</button>
  {/snippet}
</Dialog>

<style>
  :global(.edit-emote) { width: min(560px, calc(100vw - 24px)); }
  .parts { display: grid; gap: 20px; }
  .part { display: grid; gap: 10px; min-width: 0; padding-top: 16px; border-top: 1px solid var(--border); }
  .part:first-child { padding-top: 0; border-top: 0; }
  .lbl { margin: 0; font-size: var(--t-label, 12px); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .field { display: grid; gap: 4px; min-width: 0; }
  .k { font-size: var(--t-small); font-weight: 600; color: var(--muted); }
  /* The picker's label reads like the other field labels here (Name, Tags, Season). */
  .part :global(.ui-label) { font-size: var(--t-small); font-weight: 600; letter-spacing: 0; text-transform: none; color: var(--muted); }
  .hint { font-size: var(--t-small); color: var(--muted); margin: 0; }
  .check { display: flex; align-items: flex-start; gap: 10px; min-height: 44px; padding: 4px 0; cursor: pointer; }
  .check input { flex: none; width: 18px; height: 18px; margin: 2px 0 0; accent-color: var(--primary); }
  .check > span { display: grid; gap: 1px; min-width: 0; }
  .rows { list-style: none; margin: 0; padding: 0; display: grid; }
  .arow { display: grid; gap: 8px; padding: 8px 0; border-bottom: 1px solid var(--border); }
  .line { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; }
  .line .k { min-width: 100px; }
  .state { display: inline-flex; align-items: center; gap: 4px; font-size: var(--t-ui); font-weight: 600; flex: 1; min-width: 80px; }
  .state.ok :global(.icon) { color: var(--accent-text); }
  .state.wait, .state.off { color: var(--muted); }
  .btns { display: flex; flex-wrap: wrap; gap: 6px; }
  .deny { display: grid; gap: 6px; }
  .deny textarea { height: auto; padding: 8px 10px; resize: vertical; }
  .find { display: flex; gap: 8px; }
  .find input { flex: 1; min-width: 0; }
  .pick { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 4px 10px; border: 0; border-bottom: 1px solid var(--border);
    background: none; color: var(--text); font: inherit; font-size: var(--t-ui); text-align: left; cursor: pointer; }
  .pick[aria-pressed='true'] { font-weight: 700; }
  .who { flex: 1; display: grid; min-width: 0; line-height: 1.35; overflow-wrap: anywhere; }
  .login { font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  /* A name and a login can be long: the button grows instead of leaving the dialog. */
  .to { height: auto; min-height: var(--ctl-h); padding-block: 6px; white-space: normal; text-align: left; overflow-wrap: anywhere; }
  .pick[aria-pressed='true'] :global(.icon) { color: var(--accent-text); }
  .pick:focus-visible { outline-offset: -2px; }
  @media (hover: hover) { .pick:hover { background: var(--surface-2); } }
  :global(html[data-input='touch']) .pick { min-height: 44px; }
  p { margin: 0; }
</style>
