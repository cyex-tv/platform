<script lang="ts">
  // Upload standing (standing.settings, ADR 0070): the numbers of uploader karma everyone is held
  // to, tuned at runtime. Grouped number boxes (Instant approval, Points, Gains, Losses), each with
  // a short hint and its default; the same ranges as the API, checked as you type. A summary in
  // plain words under the form follows the boxes. Save sends every number (setStandingSettings,
  // audited) and applies at once; Reset to defaults fills the boxes (still needs Save); Discard
  // puts back what is saved. Stored points are never rewritten by a change.
  import { gql } from '$lib/api';
  import { count, date } from '$lib/format';
  import { SET_STANDING_SETTINGS, STANDING_SETTINGS } from '$lib/queries';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Gate from '$lib/shop/Gate.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { setStandingRules } from '$lib/standing/live.svelte';
  import { DEFAULT_RULES, RANGES, RULE_KEYS, parseRule, ruleProblems, rulesOf, summary, type RuleKey, type StandingRules } from '$lib/standing/rules';

  const editable = can('standing.settings');

  type Field = { key: RuleKey; label: string; hint: (r: StandingRules) => string; unit: string };
  type Group = { label: string; fields: Field[] };
  const ord = (n: number) => `${count(n)}${n % 100 >= 11 && n % 100 <= 13 ? 'th' : n % 10 === 1 ? 'st' : n % 10 === 2 ? 'nd' : n % 10 === 3 ? 'rd' : 'th'}`;
  const GROUPS: Group[] = [
    {
      label: 'Instant approval',
      fields: [{ key: 'threshold', label: 'Approve uploads at once from', hint: () => 'Their public listing skips review.', unit: 'points' }],
    },
    {
      label: 'Points',
      fields: [
        { key: 'floor', label: 'Floor', hint: () => 'The lowest penalties take anyone.', unit: 'points' },
        { key: 'decayFloor', label: 'Decay floor', hint: () => 'Time alone never takes points below this.', unit: 'points' },
        { key: 'seasonalMinPoints', label: 'Seasonal minimum', hint: () => 'The least points to suggest seasonal links.', unit: 'points' },
      ],
    },
    {
      label: 'Gains',
      fields: [
        { key: 'step1Points', label: 'Approval, step 1', hint: (r) => `Streak 1st to ${ord(r.step1UpTo)}.`, unit: 'points' },
        { key: 'step1UpTo', label: 'Step 1 ends at', hint: () => 'The streak where step 2 takes over.', unit: 'in a row' },
        { key: 'step2Points', label: 'Approval, step 2', hint: (r) => `Streak ${ord(r.step1UpTo + 1)} to ${ord(r.step2UpTo)}.`, unit: 'points' },
        { key: 'step2UpTo', label: 'Step 2 ends at', hint: () => 'The streak where step 3 takes over.', unit: 'in a row' },
        { key: 'step3Points', label: 'Approval, step 3', hint: (r) => `Streak ${ord(r.step2UpTo + 1)} and on.`, unit: 'points' },
        { key: 'importedPoints', label: 'Imported emote', hint: () => 'Flat, whatever the streak.', unit: 'points' },
      ],
    },
    {
      label: 'Losses',
      fields: [
        { key: 'deniedPenalty', label: 'Denied or unlisted', hint: () => 'A listing staff deny or unlist. Ends the streak.', unit: 'points' },
        { key: 'removedPenalty', label: 'Removed by staff', hint: () => 'Deleted or taken down. Ends the streak.', unit: 'points' },
        { key: 'decayPoints', label: 'Decay', hint: () => 'Taken without an upload or import. 0 turns it off.', unit: 'points' },
        { key: 'decayDays', label: 'Decay every', hint: () => 'How long without an upload before decay. A change counts again from each account’s last upload, so a shorter period can take several decays at once.', unit: 'days' },
      ],
    },
  ];

  type Saved = StandingRules & { updatedAt?: string | null; updatedBy?: { id: string; displayName: string } | null };
  let saved = $state<Saved | null>(null);
  let defaults = $state<StandingRules>({ ...DEFAULT_RULES });
  let boxes = $state<Record<RuleKey, string>>(textOf(DEFAULT_RULES));
  let touched = $state<Partial<Record<RuleKey, boolean>>>({});
  let tried = $state(false);
  let busy = $state(false);

  function textOf(r: StandingRules): Record<RuleKey, string> {
    return Object.fromEntries(RULE_KEYS.map((k) => [k, count(r[k])])) as Record<RuleKey, string>;
  }

  const L = loader(async ({ fetch }) => {
    const r = await gql(STANDING_SETTINGS, {}, fetch);
    saved = r.standingSettings;
    defaults = rulesOf(r.standingSettingsDefaults);
    boxes = textOf(r.standingSettings);
    touched = {};
    tried = false;
    return r;
  });

  const values = $derived(Object.fromEntries(RULE_KEYS.map((k) => [k, parseRule(boxes[k] ?? '')])) as Record<RuleKey, number | null>);
  const problems = $derived(ruleProblems(values));
  const valid = $derived(Object.keys(problems).length === 0);
  const next = $derived(valid ? (values as StandingRules) : null);
  const dirty = $derived(!!saved && RULE_KEYS.some((k) => values[k] !== saved![k]));
  const atDefaults = $derived(RULE_KEYS.every((k) => values[k] === defaults[k]));
  // Hints follow the boxes while they make sense, else the saved numbers.
  const shown = $derived<StandingRules>(next ?? (saved ? rulesOf(saved) : DEFAULT_RULES));

  function resetToDefaults() {
    boxes = textOf(defaults);
    touched = {};
  }
  function discard() {
    if (saved) boxes = textOf(saved);
    touched = {};
    tried = false;
  }
  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    tried = true;
    if (busy || !dirty || !next || !editable) return;
    busy = true;
    try {
      const r = (await gql(SET_STANDING_SETTINGS, { input: rulesOf(next) })).setStandingSettings;
      saved = r;
      boxes = textOf(r);
      touched = {};
      tried = false;
      setStandingRules(r);
      notify('Standing saved. It applies now.');
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Standing - Admin - cyex.tv</title></svelte:head>

<Gate permission="standing.settings">
  <Bar title="Standing">
    {#snippet actions()}
      {#if editable && L.data}
        {#if dirty}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={discard}>Discard</button>{/if}
        <button class="ui-btn secondary small" type="button" disabled={busy || atDefaults} onclick={resetToDefaults}>Reset to defaults</button>
        <button class="ui-btn primary small" type="submit" form="standing-form" disabled={busy || !dirty || !valid}>Save</button>
      {/if}
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading standing…">
    {#snippet children()}
      <form id="standing-form" class="standing" onsubmit={save} novalidate>
        <div class="groups">
          {#each GROUPS as g (g.label)}
            <fieldset class="group">
              <legend class="sr-only">{g.label}</legend>
              <div class="head" aria-hidden="true">{g.label}</div>
              <ul>
                {#each g.fields as f (f.key)}
                  {@const problem = tried || touched[f.key] ? problems[f.key] : undefined}
                  {@const changed = !!saved && values[f.key] !== saved[f.key]}
                  {@const [min, max] = RANGES[f.key].range({ ...shown, ...Object.fromEntries(Object.entries(values).filter(([, v]) => v !== null)) })}
                  <li class="item" class:changed>
                    <div class="row">
                      <span class="txt">
                        <label class="lbl" for="st-{f.key}">{f.label}</label>
                        <span class="hint" id="st-{f.key}-hint">{f.hint(shown)} Default {count(defaults[f.key])}.</span>
                      </span>
                      <span class="box">
                        <input class="ui-input ui-mono num" id="st-{f.key}" inputmode="numeric" autocomplete="off" maxlength="7"
                          bind:value={boxes[f.key]} readonly={!editable} disabled={busy}
                          oninput={() => (touched[f.key] = true)}
                          aria-invalid={problem ? 'true' : undefined}
                          aria-describedby="st-{f.key}-hint st-{f.key}-range{problem ? ` st-${f.key}-err` : ''}" />
                        <span class="unit" aria-hidden="true">{f.unit}</span>
                        <span class="sr-only" id="st-{f.key}-range">{count(min)} to {count(max)}</span>
                      </span>
                    </div>
                    {#if problem}<span class="ui-error" id="st-{f.key}-err">{problem}</span>{/if}
                  </li>
                {/each}
              </ul>
            </fieldset>
          {/each}
        </div>

        <section class="sum" aria-labelledby="st-sum-h">
          <h2 class="adm-label" id="st-sum-h">In plain words</h2>
          <p class="said" aria-live="polite">{next ? summary(next) : 'Fix the highlighted numbers to see what they do.'}</p>
          <p class="ui-hint meta">
            {#if saved?.updatedAt}Last changed {date(saved.updatedAt)}{#if saved.updatedBy}{' by '}<bdi>{saved.updatedBy.displayName}</bdi>{/if}.{/if}
            Changes apply at once to everyone. Stored points are never rewritten: an account below a raised floor reads as the floor, and its next change stores it.
          </p>
          {#if !editable}<p class="ui-hint">Requires the “Tune standing” permission to change.</p>{/if}
        </section>
      </form>
    {/snippet}
  </LoadGate>
</Gate>

<style>
  .standing { display: grid; gap: 16px; margin: 0; }
  /* The role limits' look: flat groups, an uppercase head, label and box rows with hairlines. */
  /* Columns, not a grid: a short group doesn't leave a gap under it until the next row. */
  .groups { columns: 340px; column-gap: 28px; }
  .group { margin: 0 0 16px; padding: 0 0 8px; border: 0; background: none; min-width: 0; break-inside: avoid; }
  .head { display: flex; align-items: center; min-height: 36px; padding: 0; margin-bottom: 2px;
    border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  ul { list-style: none; margin: 0; padding: 0; }
  .item { display: grid; gap: 2px; padding: 4px 0; border-bottom: 1px solid var(--border); }
  /* A changed box is filled, a little past its text, so the edits stand out before Save and nothing moves. */
  .item.changed { background: var(--row-hover); box-shadow: -8px 0 0 var(--row-hover), 8px 0 0 var(--row-hover); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; font-size: var(--t-small); }
  .txt { display: grid; gap: 1px; min-width: 0; }
  .lbl { cursor: pointer; }
  .item.changed .lbl { font-weight: 600; }
  .hint { font-size: var(--t-fine); color: var(--dim); }
  .box { display: inline-flex; align-items: center; gap: 6px; flex: none; }
  .num { width: 84px; height: var(--ctl-s); min-height: var(--ctl-s); padding: 0 8px; text-align: right; }
  .num[readonly] { color: var(--muted); }
  .unit { width: 56px; font-size: var(--t-fine); color: var(--dim); }
  .ui-error { font-size: 12px; text-align: right; }
  .sum { display: grid; gap: 6px; max-width: 760px; padding-top: 12px; border-top: 1px solid var(--border); }
  .said { margin: 0; font-size: var(--t-small); line-height: 1.55; color: var(--text); }
  .meta { margin: 0; }
  :global(html[data-input='touch']) .row { min-height: 48px; }
  :global(html[data-input='touch']) .num { height: var(--ctl-h); }
</style>
