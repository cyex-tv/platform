<script lang="ts">
  // "Report a bug" (ADR 0062), the pop-up the header's button and the phone menu's row open
  // (lib/shell/bug-report.svelte.ts; one for the whole site, in the root layout). A summary, what
  // happened (optional) and a line saying the page and the browser details go with it. One report
  // per account every 10 minutes, and none while the account is held: both are said in place of
  // the form, in the API's words (the hold is also known up front from the account).
  import { tick, untrack } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import { count } from '$lib/format';
  import { REPORT_BUG } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { bugReport, closeBugReport } from './bug-report.svelte';
  import { currentClient, reportPage } from './bug-report';
  import LimitNote from '$lib/components/LimitNote.svelte';

  const SUMMARY_MIN = 3;
  const SUMMARY_MAX = 120;
  const DETAILS_MAX = 4000;
  /** The counter shows from here on. */
  const COUNT_FROM = 3500;
  const HELD = 'You can’t send bug reports right now.';

  const uid = $props.id();
  let dlg: Dialog;
  let summaryEl = $state<HTMLInputElement>();

  type Phase = 'form' | 'sent' | 'stopped';
  let phase = $state<Phase>('form');
  let summary = $state('');
  let touched = $state(false);
  let details = $state('');
  let busy = $state(false);
  let problem = $state('');
  /** What the API said when it refused, shown in place of the form. */
  let stopped = $state('');

  const ready = $derived(summary.trim().length >= SUMMARY_MIN);

  async function begin() {
    summary = '';
    touched = false;
    details = '';
    problem = '';
    stopped = session.me?.bugReportsBlocked ? HELD : '';
    phase = stopped ? 'stopped' : 'form';
    dlg.open();
    await tick();
    summaryEl?.focus();
  }

  // Open when the site says so (the header), and say so back when it closes any way.
  $effect(() => {
    if (bugReport.open && !dlg.isOpen()) untrack(() => void begin());
    else if (!bugReport.open && dlg.isOpen()) dlg.close();
  });

  async function send(e: SubmitEvent) {
    e.preventDefault();
    if (busy || phase !== 'form' || !ready) return;
    busy = true;
    problem = '';
    try {
      await gql(REPORT_BUG, {
        input: {
          summary: summary.trim(),
          details: details.trim(),
          page: reportPage(location.pathname, location.search),
          client: currentClient(),
        },
      });
      phase = 'sent';
    } catch (err) {
      if (err instanceof ApiError && (err.code === 'bug_report_too_soon' || err.code === 'bug_reports_blocked')) {
        stopped = err.message || (err.code === 'bug_reports_blocked' ? HELD : '');
        phase = 'stopped';
      } else {
        problem = err instanceof Error && err.message ? err.message : 'Couldn’t send the report. Try again.';
      }
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dlg} title="Report a bug" {busy} guard={phase === 'form' && !!details.trim()} onsubmit={send} onclose={closeBugReport}>
  {#if phase === 'form'}
    <label class="ui-field">
      <span class="ui-label">Summary</span>
      <input class="ui-input" type="text" bind:this={summaryEl} bind:value={summary} maxlength={SUMMARY_MAX} autocomplete="off" aria-required="true" aria-invalid={touched && !ready ? 'true' : undefined} aria-describedby={touched && !ready ? `${uid}-min` : undefined} onblur={() => (touched = true)} placeholder="What went wrong, in a few words" />
    </label>
    {#if touched && !ready}<p class="ui-error" id="{uid}-min">At least {SUMMARY_MIN} characters.</p>{/if}
    <LimitNote value={summary} max={SUMMARY_MAX} />
    <label class="ui-field">
      <span class="ui-label">What happened</span>
      <textarea class="ui-input" rows="5" bind:value={details} maxlength={DETAILS_MAX} aria-describedby="{uid}-count" placeholder="What you did, what you expected and what you saw (optional)"></textarea>
      <span class="ui-hint count" id="{uid}-count">{#if details.length >= COUNT_FROM}{count(details.length)} / {count(DETAILS_MAX)}{/if}</span>
    </label>
    <p class="ui-hint">The page you’re on and your browser details are sent with it.</p>
    {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  {:else if phase === 'sent'}
    <p class="said" role="status">Thanks, we got it.</p>
  {:else}
    <p class="said" role="status">{stopped}</p>
  {/if}
  {#snippet footer()}
    {#if phase === 'form'}
      <button class="ui-btn secondary" type="button" onclick={() => dlg.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={busy || !ready}>{busy ? 'Sending…' : 'Send'}</button>
    {:else}
      <button class="ui-btn {phase === 'sent' ? 'primary' : 'secondary'}" type="button" onclick={() => dlg.close()}>Close</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  textarea { resize: vertical; min-height: 96px; }
  p { margin: 0; }
  .said { font-size: var(--t-ui); overflow-wrap: anywhere; }
  /* Reserved, so the line appearing near the limit doesn't move the dialog. */
  .count { min-height: 1.4em; text-align: right; font-variant-numeric: tabular-nums; }
</style>
