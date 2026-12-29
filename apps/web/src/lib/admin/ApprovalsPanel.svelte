<script lang="ts">
  // An upload's two approvals (ADR 0039) for staff, after the first verdict: public listing and
  // personal use, each with its state and an Approve / Deny that changes it (reviewApprovals with
  // onlyPending false, audited, the owner is told). A denial asks for a reason the owner sees. It
  // replaces the old Emote flags panel in the review detail and on the account page. A reviewer
  // holds emotes.review for the listing and emotes.review_personal for personal use; a part they
  // can't change shows its state only. Rejected and taken-down emotes can't be reviewed this way.
  // A denial being written belongs to its emote: with another one shown, the form is closed and empty.
  // Each change says which name was on screen; the API refuses it for an emote renamed since, and
  // `onreload` then reads that one emote again.
  //   <ApprovalsPanel emote={e} onsaved={(a, id) => ...} />
  import { gql } from '$lib/api';
  import { clean } from '$lib/format';
  import { REVIEW_APPROVALS } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { seenInput, seenOf } from './review/seen';
  import { APPROVAL_LABEL, approvalsInput, TOO_WIDE_FOR_PERSONAL, tooWideForPersonal, type Approvals, type Decision } from './queue';

  type Props = {
    emote: { id: string; name: string; tags?: readonly string[]; state: string; approvals?: Approvals | null; files?: readonly { name: string; width: number; height: number }[] | null };
    /** The API took the change: the approvals now of the emote with this ID (another one may be shown by then). */
    onsaved?: (a: Approvals, id: string) => void;
    /** Reads the emote with this ID again; without it a refused change only says why. */
    onreload?: (id: string) => void;
    id?: string;
  };
  let { emote, onsaved, onreload, id = 'approvals' }: Props = $props();

  const PARTS = [
    { key: 'listing' as const, label: 'Public listing', field: 'publicListing' as const, perm: 'emotes.review', hint: 'Shown in search, browse, and on the creator’s page.' },
    { key: 'personal' as const, label: 'Personal use', field: 'personalUse' as const, perm: 'emotes.review_personal', hint: 'Can be a personal emote, shown wherever its owner chats.' },
  ];

  // What the API last said (the emote given, then each save's answer).
  let now = $state<Approvals>({ publicListing: 'PENDING', personalUse: 'PENDING' });
  $effect(() => {
    if (emote.approvals) now = { ...emote.approvals };
  });
  const wide = $derived(tooWideForPersonal(emote));
  const locked = $derived(emote.state === 'REJECTED' || emote.state === 'TAKEN_DOWN');

  let saving = $state(false);
  let problem = $state('');
  /** The emote isn't what is shown here any more. */
  let stale = $state(false);
  // The denial being written: which part, and why.
  let denying = $state<'listing' | 'personal' | null>(null);
  let reason = $state('');
  // By ID: the same upload read again keeps what is being typed.
  const shown = $derived(emote.id);
  $effect.pre(() => {
    void shown;
    denying = null;
    reason = '';
    problem = '';
    stale = false;
  });

  async function save(d: Decision, why?: string) {
    if (saving) return;
    saving = true;
    problem = '';
    stale = false;
    const { id: of, name } = emote;
    const next = { ...now };
    if (d.listing) next.publicListing = d.listing === 'APPROVE' ? 'APPROVED' : 'DENIED';
    if (d.personal) next.personalUse = d.personal === 'APPROVE' ? 'APPROVED' : 'DENIED';
    // The answer may come when another emote is shown: it is still said, but changes nothing here.
    const failed = (text: string) => (shown === of ? (problem = text) : notify(`${clean(name)}: ${text}`, true));
    try {
      const out = (await gql(REVIEW_APPROVALS, { ids: [of], input: { ...approvalsInput(d, why), onlyPending: false }, seen: [seenInput(seenOf(emote))], idempotencyKey: crypto.randomUUID() })).reviewApprovals;
      if (out.failed.length) {
        stale = shown === of && out.failed[0].code === 'not_pending';
        return void failed(out.failed[0].message || 'Couldn’t save approvals. Try again.');
      }
      if (shown === of) {
        now = next;
        denying = null;
        reason = '';
      }
      notify(`Saved approvals for ${clean(name)}. The owner has been notified.`, false);
      onsaved?.(next, of);
    } catch (err) {
      failed(err instanceof Error && err.message ? err.message : 'Couldn’t save approvals. Try again.');
    } finally {
      saving = false;
    }
  }
  const approve = (k: 'listing' | 'personal') => save(k === 'listing' ? { listing: 'APPROVE' } : { personal: 'APPROVE' });
  function deny(ev: SubmitEvent) {
    ev.preventDefault();
    const why = reason.trim();
    if (!denying) return;
    // The reason is optional: none given, none sent.
    void save(denying === 'listing' ? { listing: 'DENY' } : { personal: 'DENY' }, why || undefined);
  }
</script>

<div class="ap" id={id}>
  <ul class="rows" aria-label="Approvals">
    {#each PARTS as p (p.key)}
      {@const value = now[p.field]}
      <li>
        <div class="what">
          <span class="nm">{p.label}</span>
          <span class="st" class:ok={value === 'APPROVED'} class:bad={value === 'DENIED'}>{APPROVAL_LABEL[value] ?? value}</span>
        </div>
        <p class="ui-hint">{p.hint}</p>
        {#if !locked && can(p.perm)}
          {@const blocked = p.key === 'personal' && wide}
          <div class="acts">
            {#if value !== 'APPROVED'}<button class="ui-btn secondary small" type="button" disabled={saving || blocked} title={blocked ? TOO_WIDE_FOR_PERSONAL : undefined} aria-describedby={blocked ? `${id}-wide` : undefined} onclick={() => approve(p.key)}>Approve</button>{/if}
            {#if value !== 'DENIED'}<button class="ui-btn secondary small" type="button" disabled={saving} aria-expanded={denying === p.key} aria-controls="{id}-deny" onclick={() => ((denying = denying === p.key ? null : p.key), (reason = ''))}>Deny</button>{/if}
          </div>
          {#if p.key === 'personal' && wide && value !== 'APPROVED'}<p class="ui-hint" id="{id}-wide">{TOO_WIDE_FOR_PERSONAL}</p>{/if}
        {/if}
      </li>
    {/each}
  </ul>
  {#if locked}
    <p class="ui-hint">Rejected or taken-down emotes can’t be reviewed again.</p>
  {/if}
  {#if denying}
    <form class="deny" id="{id}-deny" onsubmit={deny}>
      <label class="ui-field">
        <span class="ui-label">Why {denying === 'listing' ? 'it isn’t listed' : 'it isn’t a personal emote'} <span class="opt">(optional)</span></span>
        <textarea class="ui-input" rows="2" maxlength="500" bind:value={reason} disabled={saving} placeholder="Shown to the owner. Leave empty to deny without a reason."></textarea>
      </label>
      <div class="ui-actions">
        <button class="ui-btn danger small" type="submit" disabled={saving}>{saving ? 'Saving…' : denying === 'listing' ? 'Deny public listing' : 'Deny personal use'}</button>
        <button class="ui-btn ghost small" type="button" disabled={saving} onclick={() => ((denying = null), (reason = ''))}>Cancel</button>
      </div>
    </form>
  {/if}
  {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  {#if stale && onreload}<button class="ui-btn secondary small again" type="button" onclick={() => { problem = ''; stale = false; onreload(emote.id); }}>Reload it</button>{/if}
</div>

<style>
  .ap { display: grid; gap: 12px; padding: 12px 0 4px; }
  .ap p { margin: 0; }
  .rows { list-style: none; margin: 0; padding: 0; display: grid; border: 1px solid var(--border); }
  .rows li { display: grid; gap: 4px; padding: 10px 12px; }
  .rows li + li { border-top: 1px solid var(--border); }
  .what { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
  .nm { font-size: var(--t-small); font-weight: 600; }
  .st { font-size: var(--t-small); color: var(--muted); }
  .st.ok { color: var(--green); }
  .st.bad { color: var(--red); }
  .acts { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 4px; }
  .deny { display: grid; gap: 8px; }
  .again { justify-self: start; }
  .opt { font-weight: 400; text-transform: none; letter-spacing: 0; color: var(--dim); }
</style>
