<script lang="ts">
  // Give the event's set (and its badges and paints) to one account by its ID, or to a pasted list
  // of up to 1.000 Twitch or Kick logins or IDs. A list answers with who got it, who had it
  // already and who has no account; running it again is safe. A code batch can give it too.
  import { gql } from '$lib/api';
  import { eventMessage, LIST_MAX } from '$lib/admin/events';
  import { parseLogins } from '$lib/admin/bulk';
  import { clean, count } from '$lib/format';
  import type { AdminEventFieldsFragment, GrantEventSetListMutation, Platform } from '$lib/gql/graphql';
  import { GRANT_EVENT_SET, GRANT_EVENT_SET_LIST } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can } from '$lib/tool/session.svelte';

  let { event, ongranted }: { event: AdminEventFieldsFragment; ongranted: () => void } = $props();
  const canGrant = can('events.grant');

  let accountId = $state('');
  let oneReason = $state('');
  let oneBusy = $state(false);
  let oneProblem = $state<string | null>(null);

  let platform = $state<Platform>('TWITCH');
  let text = $state('');
  let reason = $state('');
  let busy = $state(false);
  let problem = $state<string | null>(null);
  let outcome = $state<GrantEventSetListMutation['grantEventSetList'] | null>(null);

  const parsed = $derived(parseLogins(text, LIST_MAX));
  const live = $derived(event.state !== 'ENDED');
  const lists = $derived(outcome ? [{ label: 'Granted', names: outcome.granted }, { label: 'Already held it', names: outcome.already }, { label: 'No account found, or the login couldn’t be checked now', names: outcome.notFound }, { label: 'You can’t give it to yourself', names: outcome.refused }] : []);

  async function grantOne(e: SubmitEvent) {
    e.preventDefault();
    const id = accountId.trim();
    if (!id || oneBusy) return;
    oneBusy = true;
    oneProblem = null;
    try {
      const gave = (await gql(GRANT_EVENT_SET, { eventId: event.id, accountId: id, reason: oneReason.trim() || null })).grantEventSet;
      notify(gave ? 'Set granted.' : 'That account already holds the set.');
      if (gave) {
        accountId = '';
        ongranted();
      }
    } catch (err) {
      oneProblem = eventMessage(err);
    } finally {
      oneBusy = false;
    }
  }

  async function grantList(e: SubmitEvent) {
    e.preventDefault();
    if (!parsed.logins.length || parsed.extra || busy) return;
    busy = true;
    problem = null;
    try {
      outcome = (await gql(GRANT_EVENT_SET_LIST, { eventId: event.id, input: { platform, users: parsed.logins, reason: reason.trim() || null } })).grantEventSetList;
      if (outcome.granted.length) ongranted();
    } catch (err) {
      problem = eventMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

{#if !canGrant}
  <p class="ui-hint pad">Granting needs the <code>events.grant</code> permission.</p>
{:else}
  <form onsubmit={grantOne} aria-label="Grant to one account">
    <section class="adm-flat" aria-labelledby="g-one">
      <h2 class="adm-label" id="g-one">One account</h2>
      <label class="adm-lv">
        <span class="l">Account ID</span>
        <span class="v"><input class="ui-input mono" bind:value={accountId} autocomplete="off" spellcheck="false" /></span>
      </label>
      <label class="adm-lv">
        <span class="l">Reason<small>Optional, kept in the audit log</small></span>
        <span class="v"><input class="ui-input" bind:value={oneReason} maxlength="500" /></span>
      </label>
      {#if oneProblem}<p class="problem" role="alert">{oneProblem}</p>{/if}
      <div class="adm-acts row"><button class="ui-btn primary" type="submit" disabled={!accountId.trim() || oneBusy}>Grant set</button></div>
    </section>
  </form>

  <form onsubmit={grantList} aria-label="Grant to a list">
    <section class="adm-flat" aria-labelledby="g-list">
      <h2 class="adm-label" id="g-list">A list <span class="n" aria-live="polite">{#if parsed.logins.length}{count(parsed.logins.length)} {parsed.logins.length === 1 ? 'entry' : 'entries'}{#if parsed.extra}<span class="miss">{' · '}{count(parsed.extra)} over the limit</span>{/if}{/if}</span></h2>
      <label class="adm-lv">
        <span class="l">Platform</span>
        <span class="v">
          <select class="ui-input" bind:value={platform}>
            <option value="TWITCH">Twitch</option>
            <option value="KICK">Kick</option>
          </select>
        </span>
      </label>
      <label class="adm-lv top">
        <span class="l">Logins or IDs<small>Up to 1.000, one per line or separated by commas.</small></span>
        <span class="v"><textarea class="ui-input logins" rows="7" bind:value={text} spellcheck="false" autocomplete="off" placeholder={'nora\nlumen_fox\n123456789'} aria-invalid={parsed.extra ? 'true' : undefined} aria-describedby={parsed.extra ? 'g-over' : undefined}></textarea>{#if parsed.extra}<span class="ui-error" id="g-over" role="alert">{count(parsed.extra)} over the {count(LIST_MAX)} a grant takes. Remove them to go on.</span>{/if}</span>
      </label>
      <label class="adm-lv">
        <span class="l">Reason<small>Optional, kept in the audit log</small></span>
        <span class="v"><input class="ui-input" bind:value={reason} maxlength="500" /></span>
      </label>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <div class="adm-acts row">
        <button class="ui-btn primary" type="submit" disabled={!parsed.logins.length || !!parsed.extra || busy}>{busy ? 'Granting…' : `Grant to ${count(parsed.logins.length)}`}</button>
      </div>
    </section>
  </form>

  {#if outcome}
    <section class="adm-flat" aria-labelledby="g-out" aria-live="polite">
      <h2 class="adm-label" id="g-out">Result</h2>
      <dl class="adm-kv">
        <dt>Granted</dt><dd>{count(outcome.granted.length)}</dd>
        <dt>Already held it</dt><dd>{count(outcome.already.length)}</dd>
        <dt>No account</dt><dd class:miss={outcome.notFound.length > 0}>{count(outcome.notFound.length)}</dd>
        {#if outcome.refused.length}<dt>Your own account</dt><dd class="miss">{count(outcome.refused.length)}</dd>{/if}
      </dl>
      {#each lists as { label, names } (label)}
        {#if names.length}
          <h3 class="adm-label sub">{label}</h3>
          <p class="names"><bdi>{names.map(clean).join(', ')}</bdi></p>
        {/if}
      {/each}
    </section>
  {/if}

  <section class="adm-flat" aria-labelledby="g-code">
    <h2 class="adm-label" id="g-code">Redeem codes</h2>
    <p class="ui-hint">A code batch can give this set too, with the event’s badges and paints.</p>
    {#if canAny('codes.manage', 'codes.create')}
      <p><a class="ui-btn secondary small" href="/admin/shop/codes?event={encodeURIComponent(event.id)}">Make a code batch</a></p>
    {/if}
    {#if !live}<p class="ui-hint">The event has ended; holders keep their set, and staff can still grant it.</p>{/if}
  </section>
{/if}

<style>
  form { display: grid; }
  .pad { padding: 16px; }
  .mono { font-family: var(--font-mono); }
  .n { margin-left: 8px; font-family: var(--font-mono); color: var(--dim); }
  .miss { color: var(--red); }
  .logins { resize: vertical; min-height: 140px; width: 100%; font-family: var(--font-mono, ui-monospace, monospace); font-size: 13px; }
  :global(html[data-input='touch']) .logins { font-size: 16px; }
  .adm-lv.top { align-items: start; }
  .adm-lv .v .ui-input { flex: 1 1 200px; min-width: 0; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .ui-hint { margin: 0; }
  .sub { padding-top: 8px; }
  .names { margin: 0; font-family: var(--font-mono); font-size: var(--t-small); overflow-wrap: anywhere; }
</style>
