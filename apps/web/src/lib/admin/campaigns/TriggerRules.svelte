<script lang="ts">
  // Admin, Campaigns: the trigger rules (ADR 0060). Each rule is JSON staff import: which event, under
  // which conditions, opens which campaign. The list shows its name, event, what it opens and how often
  // it fired, with an on/off switch, Edit, Copy JSON, and Delete while it never fired. "Import JSON" and Edit open one dialog:
  // a monospace editor checked live by the API (every problem with its path), a template per event with
  // a campaign filled in, the event's fields for reference, and Save (also Ctrl+Enter).
  import { gql } from '$lib/api';
  import { campaignState, triggerLabel } from '$lib/admin/campaigns';
  import { CAMPAIGN_PLACEHOLDER, fillTemplate, firedText, givesText, idOf, ruleMessage, tidy } from '$lib/admin/campaign-rules';
  import { berlinDateTime } from '$lib/admin/subscriber-rewards';
  import Box from '$lib/admin/ui/Box.svelte';
  import { copy } from '$lib/clipboard.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean, count } from '$lib/format';
  import type { CampaignRuleCatalogQuery, CampaignRuleFieldsFragment, ValidateCampaignRuleQuery } from '$lib/gql/graphql';
  import { CAMPAIGN_RULE_CATALOG, CAMPAIGN_RULES, DELETE_CAMPAIGN_RULE, IMPORT_CAMPAIGN_RULE, SET_CAMPAIGN_RULE_ENABLED, VALIDATE_CAMPAIGN_RULE } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { canAny } from '$lib/tool/can-any';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';

  type Rule = CampaignRuleFieldsFragment;
  type Catalog = CampaignRuleCatalogQuery['campaignRuleCatalog'];
  type Check = ValidateCampaignRuleQuery['validateCampaignRule'];
  type Campaign = { id: string; name: string; trigger: string; enabled: boolean; startsAt: string; endsAt?: string | null };

  const mayEdit = $derived(canAny('campaigns.manage', 'campaigns.edit'));
  const mayDelete = $derived(canAny('campaigns.manage', 'campaigns.delete'));
  let { campaigns = [] }: { campaigns?: readonly Campaign[] } = $props();

  const L = loader(async ({ fetch }) => {
    const [rules, catalog] = await Promise.all([gql(CAMPAIGN_RULES, {}, fetch), gql(CAMPAIGN_RULE_CATALOG, {}, fetch)]);
    return { rules: rules.campaignRules, catalog: catalog.campaignRuleCatalog };
  });

  let dialog = $state<Dialog>();
  let area = $state<HTMLTextAreaElement>();
  let editing = $state<Rule | null>(null);
  let text = $state('');
  let start = $state('');
  let check = $state<Check | null>(null);
  let checking = $state(false);
  let checkFailed = $state<string | null>(null);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let pickEvent = $state('');
  let pickCampaign = $state('');

  const dirty = $derived(text !== start);
  const catalog = $derived<Catalog | null>(L.data?.catalog ?? null);
  // The event the editor's JSON names (for the field reference), else the one picked for a template.
  const shownEvent = $derived.by(() => {
    let name = pickEvent;
    try {
      const e = (JSON.parse(text) as { event?: unknown } | null)?.event;
      if (typeof e === 'string') name = e;
    } catch {
      // Not JSON yet: the picked event.
    }
    return catalog?.events.find((e) => e.name === name) ?? null;
  });
  // Campaigns a rule would name by id: those only rules open first, then the rest; ended ones last.
  const targets = $derived(
    [...campaigns].sort((a, b) => Number(a.trigger !== 'RULES') - Number(b.trigger !== 'RULES') || Number(campaignState(a) === 'Ended') - Number(campaignState(b) === 'Ended')),
  );
  const replaces = $derived(idOf(text));

  function put(r: Rule) {
    if (!L.data) return;
    const list = L.data.rules;
    L.set({ ...L.data, rules: list.some((x) => x.id === r.id) ? list.map((x) => (x.id === r.id ? r : x)) : [...list, r] });
  }

  function open(r: Rule | null) {
    editing = r;
    text = r ? tidy(r.json) : '';
    start = text;
    check = null;
    checkFailed = null;
    problem = null;
    pickEvent = r?.event ?? catalog?.events[0]?.name ?? '';
    pickCampaign = targets[0]?.id ?? '';
    dialog?.open();
    if (!r) void Promise.resolve().then(() => area?.focus());
  }

  function insertTemplate() {
    const e = catalog?.events.find((x) => x.name === pickEvent);
    if (!e) return;
    text = tidy(fillTemplate(e.template, pickCampaign || null));
    area?.focus();
  }

  // Live validation: 300 ms after the last keystroke; an older answer never overwrites a newer one.
  let seq = 0;
  $effect(() => {
    const body = text;
    const mine = ++seq;
    if (!body.trim()) {
      check = null;
      checking = false;
      checkFailed = null;
      return;
    }
    checking = true;
    const t = setTimeout(async () => {
      try {
        const r = (await gql(VALIDATE_CAMPAIGN_RULE, { json: body })).validateCampaignRule;
        if (mine !== seq) return;
        check = r;
        checkFailed = null;
      } catch (err) {
        if (mine !== seq) return;
        check = null;
        checkFailed = ruleMessage(err);
      } finally {
        if (mine === seq) checking = false;
      }
    }, 300);
    return () => clearTimeout(t);
  });

  const canSave = $derived(!!check?.ok && !checking && !saving);

  async function save(e?: SubmitEvent) {
    e?.preventDefault();
    if (!canSave) return;
    saving = true;
    problem = null;
    try {
      const r = (await gql(IMPORT_CAMPAIGN_RULE, { json: text })).importCampaignRule;
      const made = !L.data?.rules.some((x) => x.id === r.id);
      put(r);
      start = text;
      dialog?.close();
      notify(`${clean(r.name)} ${made ? 'imported' : 'saved'}.`);
    } catch (err) {
      problem = ruleMessage(err);
    } finally {
      saving = false;
    }
  }

  function keys(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void save();
    }
  }

  async function toggle(r: Rule, on: boolean) {
    busy = r.id;
    try {
      put((await gql(SET_CAMPAIGN_RULE_ENABLED, { id: r.id, enabled: on })).setCampaignRuleEnabled);
      notify(`${clean(r.name)} ${on ? 'on' : 'off'}.`);
    } catch (err) {
      notify(ruleMessage(err), true);
    } finally {
      busy = null;
    }
  }

  async function remove(r: Rule) {
    busy = r.id;
    try {
      await gql(DELETE_CAMPAIGN_RULE, { id: r.id });
      if (L.data) L.set({ ...L.data, rules: L.data.rules.filter((x) => x.id !== r.id) });
      notify(`${clean(r.name)} deleted.`);
    } catch (err) {
      notify(ruleMessage(err), true);
    } finally {
      busy = null;
    }
  }

  async function copyJson(r: Rule) {
    const ok = await copy(tidy(r.json));
    notify(ok ? `JSON of ${clean(r.name)} copied.` : 'Copying failed. Open Edit and copy it from there.', !ok);
  }

  async function copyId() {
    if (!pickCampaign) return;
    const ok = await copy(pickCampaign);
    notify(ok ? 'Campaign ID copied.' : 'Copying failed.', !ok);
  }

  const status = $derived.by(() => {
    if (!text.trim()) return { tone: 'dim', line: 'Paste a rule, or insert a template.' };
    if (checking) return { tone: 'dim', line: 'Checking…' };
    if (checkFailed) return { tone: 'bad', line: checkFailed };
    if (!check) return { tone: 'dim', line: '' };
    if (!check.ok) return { tone: 'bad', line: `${count(check.problems.length)} ${check.problems.length === 1 ? 'problem' : 'problems'}` };
    return { tone: 'ok', line: replaces && L.data?.rules.some((x) => x.id === replaces) ? `Valid. Save replaces the trigger “${replaces}”.` : 'Valid. Save makes a new trigger.' };
  });
</script>

<Box title="Triggers" count={L.data ? `${count(L.data.rules.length)} ${L.data.rules.length === 1 ? 'rule' : 'rules'}` : null}>
  {#snippet actions()}
    {#if mayEdit}<button class="ui-btn secondary small" type="button" disabled={!L.data} onclick={() => open(null)}><Icon name="plus" size={15} />Import JSON</button>{/if}
  {/snippet}
  <LoadGate source={L} label="Loading triggers…">
    {#snippet children(d)}
      {#if !d.rules.length}
        <p class="box-none">No triggers yet. A trigger opens a campaign for people who did something, like importing their emotes.</p>
      {:else}
        <table class="adm-table stack rules">
          <thead>
            <tr>
              <th>Trigger</th>
              <th style="width:150px">Event</th>
              <th>Opens</th>
              <th style="width:220px">Fired</th>
              <th style="width:250px"><span class="sr">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each d.rules as r (r.id)}
              <tr data-row data-item={r.id}>
                <td class="ell pk"><span class="txt"><span class="nm"><bdi>{clean(r.name)}</bdi></span><span class="sub mono">{r.id}</span></span></td>
                <td class="mono" data-l="Event">{r.event}</td>
                <td class="ell" data-l="Opens"><span class="cut">{givesText(r, campaigns, triggerLabel)}</span></td>
                <td data-l="Fired"><span class="txt"><span>{firedText(r.fired)}</span>{#if r.lastFiredAt}<span class="sub mono">Last {berlinDateTime(r.lastFiredAt)}</span>{/if}</span></td>
                <td><span class="acts">
                  <input class="ui-switch" type="checkbox" role="switch" aria-label={`${clean(r.name)} on`} checked={r.enabled} disabled={!mayEdit || busy === r.id}
                    onchange={(e) => { const on = e.currentTarget.checked; e.currentTarget.checked = r.enabled; void toggle(r, on); }} />
                  {#if mayEdit}<button class="ui-btn secondary small" type="button" aria-label="Edit {clean(r.name)}" onclick={() => open(r)}>Edit</button>{/if}
                  <button class="ui-btn secondary small" type="button" onclick={() => copyJson(r)} aria-label={`Copy JSON of ${clean(r.name)}`}>Copy JSON</button>
                  {#if mayDelete && r.fired === 0}<Confirm small label="Delete" name={clean(r.name)} confirm="Click again to delete it" wide busy={busy === r.id} onconfirm={() => remove(r)} />{/if}
                </span></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/snippet}
  </LoadGate>
</Box>

<Dialog bind:this={dialog} title={editing ? `Edit ${clean(editing.name)}` : 'Import trigger'} wide class="rule-dialog" busy={saving} guard={dirty} onsubmit={save}>
  <div class="tpl">
    <label class="pick"><span class="l">Event</span>
      <select class="ui-input" bind:value={pickEvent}>{#each catalog?.events ?? [] as e (e.name)}<option value={e.name}>{e.name}</option>{/each}</select>
    </label>
    <label class="pick"><span class="l">Campaign</span>
      <select class="ui-input" bind:value={pickCampaign}>
        <option value="">None (placeholder)</option>
        {#each targets as c (c.id)}<option value={c.id}>{clean(c.name)}{c.trigger === 'RULES' ? '' : ` · ${triggerLabel(c.trigger)}`}</option>{/each}
      </select>
    </label>
    <span class="btns">
      <button class="ui-btn secondary" type="button" onclick={insertTemplate} disabled={!pickEvent}>Template</button>
      <button class="ui-btn secondary" type="button" onclick={copyId} disabled={!pickCampaign}>Copy ID</button>
    </span>
  </div>
  <label class="editor">
    <span class="sr">Rule JSON</span>
    <textarea bind:this={area} aria-label="Rule JSON" class="ui-input code" rows="16" spellcheck="false" autocapitalize="off" autocomplete="off" bind:value={text}
      aria-invalid={check && !check.ok ? 'true' : undefined} aria-describedby="rule-status" onkeydown={keys}
      placeholder={`{\n  "version": 1,\n  "name": "…",\n  "event": "emotes.imported",\n  "when": [],\n  "gives": { "campaign": "${CAMPAIGN_PLACEHOLDER}" },\n  "enabled": false\n}`}></textarea>
  </label>
  <div class="status" id="rule-status" aria-live="polite">
    <p class="line {status.tone}">{#if status.tone === 'ok'}<Icon name="check" size={14} />{/if}{status.line}</p>
    {#if check && !check.ok}
      <ul class="problems">
        {#each check.problems as p, i (i)}<li><code>{p.path || '(document)'}</code><span>{p.message}</span></li>{/each}
      </ul>
    {/if}
    {#if check?.ok && check.notes.length}
      <ul class="notes">{#each check.notes as n, i (i)}<li>{n}</li>{/each}</ul>
    {/if}
  </div>
  {#if shownEvent}
    <details class="ref">
      <summary>Fields of <code>{shownEvent.name}</code></summary>
      <p class="desc">{shownEvent.description}</p>
      <ul>
        {#each shownEvent.fields as f (f.name)}
          <li><code>{f.name}</code><span class="kind">{f.kind.toLowerCase()}</span><span class="what">{`${f.description}${f.values.length ? ` Takes ${f.values.join(', ')}.` : ''} Ops: ${f.ops.join(', ')}.`}</span></li>
        {/each}
      </ul>
    </details>
  {/if}
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => (text = tidy(text))} disabled={!text.trim()}>Format</button>
    <span class="grow"></span>
    <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={!canSave}>{saving ? 'Saving…' : 'Save'}</button>
  {/snippet}
</Dialog>

<style>
  .rules { table-layout: fixed; }
  .txt { display: grid; line-height: 1.25; min-width: 0; }
  .nm, .cut { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  .pk { font-weight: 600; }
  .mono { font-family: var(--font-mono); font-size: var(--t-fine); }
  .acts { display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .tpl { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; }
  .pick { display: grid; gap: 4px; flex: 1 1 180px; min-width: 0; }
  .pick .l { font-size: var(--t-fine); font-weight: 600; color: var(--muted); }
  .btns { display: inline-flex; gap: 8px; }
  .btns .ui-btn { min-height: var(--ctl-h); }
  .editor { display: block; }
  textarea.code { display: block; min-height: 280px; resize: vertical; font-family: var(--font-mono); font-size: var(--t-fine); line-height: 1.5; tab-size: 2; white-space: pre; overflow: auto; overscroll-behavior: contain; }
  .status { display: grid; gap: 6px; min-height: 22px; }
  .line { display: flex; align-items: center; gap: 6px; margin: 0; font-size: var(--t-small); }
  .line.dim { color: var(--dim); }
  .line.ok { color: var(--green); }
  .line.bad { color: var(--red); }
  .problems, .notes, .ref ul { display: grid; gap: 4px; margin: 0; padding: 0; list-style: none; font-size: var(--t-small); }
  .problems li { display: grid; grid-template-columns: minmax(0, max-content) minmax(0, 1fr); gap: 4px 10px; }
  .problems code, .ref code { font-family: var(--font-mono); font-size: var(--t-fine); color: var(--text); overflow-wrap: anywhere; }
  .problems span { color: var(--red); }
  .notes li { color: var(--muted); }
  .ref { font-size: var(--t-small); }
  .ref summary { cursor: pointer; min-height: 28px; display: flex; align-items: center; gap: 4px; color: var(--muted); font-weight: 600; }
  .ref summary:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--r-ctl, 3px); }
  .ref .desc { margin: 4px 0 8px; color: var(--muted); }
  .ref li { display: grid; grid-template-columns: 150px 64px minmax(0, 1fr); gap: 2px 10px; }
  .ref .kind { font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); }
  .ref .what { color: var(--muted); }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); white-space: pre-line; }
  .grow { flex: 1; }
  @media (max-width: 719.98px) {
    .rules .cut { white-space: normal; }
    .rules .acts { flex-wrap: wrap; justify-content: flex-start; }
  }
  @media (max-width: 639.98px) {
    .problems li, .ref li { grid-template-columns: minmax(0, 1fr); }
    .btns { flex: 1 1 100%; }
    .btns .ui-btn { flex: 1; }
  }
  :global(.rule-dialog.ui-dialog) { width: min(760px, calc(100vw - 24px)); }
</style>
