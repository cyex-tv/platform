<script lang="ts">
  // Admin: campaigns (campaigns.manage, ADR 0056, 0081). A campaign gives people who did something
  // (for now: imported emotes) free subscription days at once, or a Polar trial with a card. The list
  // shows each campaign's state, window (Berlin time), reward and how many people were triggered,
  // started and claimed;
  // create and edit open a dialog; the switch turns one on or off; one nobody started claiming can be removed.
  // The API takes a campaign whole, so a change is laid over the campaign as it is now, read again right
  // before; if someone else changed it since this page showed it, nothing is saved and the list shows theirs.
  // Under it, the trigger rules (ADR 0060) that open campaigns: JSON staff import, edit and switch.
  import { gql } from '$lib/api';
  import DateInput from '$lib/components/DateInput.svelte';
  import { asInput, BODY_MAX, campaignMessage, campaignState, canDelete, daysMax, DEFAULT_DAYS, NAME_MAX, NOTE_MAX, parseDays, problems as formProblems, isMove, isTrialReward, rewardFor, REWARDS, repeatFor, repeatOf, repeatsFor, rewardOf, rewardSub, TITLE_MAX, TRIGGERS, triggerLabel, trialText, windowParts, type Form } from '$lib/admin/campaigns';
  import TriggerRules from '$lib/admin/campaigns/TriggerRules.svelte';
  import { onlyChanged } from '$lib/admin/only-changed';
  import { fromBerlinInput, toBerlinInput } from '$lib/admin/subscriber-rewards';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count } from '$lib/format';
  import type { CampaignFieldsFragment, CampaignRepeat, CampaignReward, CampaignTrigger } from '$lib/gql/graphql';
  import { CAMPAIGNS, CREATE_CAMPAIGN, DELETE_CAMPAIGN, UPDATE_CAMPAIGN } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import { CAMPAIGN_PERMISSIONS } from '$lib/admin/permissions';
  import { canAny } from '$lib/tool/can-any';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  const dateId = $props.id();

  type Campaign = CampaignFieldsFragment;

  const mayEdit = $derived(canAny('campaigns.manage', 'campaigns.edit'));
  const mayDelete = $derived(canAny('campaigns.manage', 'campaigns.delete'));
  const L = loader(async ({ fetch }) => (await gql(CAMPAIGNS, {}, fetch)).campaigns);

  let dialog = $state<Dialog>();
  let editing = $state<Campaign | null>(null);
  let f = $state<Form>(blank());
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let busy = $state<string | null>(null);

  function blank(): Form {
    return { name: '', title: '', body: '', trigger: TRIGGERS[0].value, reward: REWARDS[0].value, days: String(DEFAULT_DAYS), autoRenew: false, repeat: 'ONCE', enabled: false, starts: toBerlinInput(new Date().toISOString()), ends: '', note: '' };
  }
  const found = $derived(formProblems(f, editing));
  const errors = $derived(tried ? found : {});
  const reward = $derived(rewardFor(f.trigger, f.reward));
  let start = $state<Form>(blank());
  const dirty = $derived(JSON.stringify(f) !== JSON.stringify(start));

  function formOf(c: Campaign): Form {
    return {
      name: c.name, title: c.title, body: c.body ?? '', trigger: c.trigger, reward: c.reward, days: String(c.trialDays), autoRenew: c.autoRenew, repeat: c.repeat, enabled: c.enabled,
      starts: toBerlinInput(c.startsAt), ends: toBerlinInput(c.endsAt), note: c.note ?? '',
    };
  }
  function open(c: Campaign | null) {
    editing = c;
    f = c ? formOf(c) : blank();
    start = { ...f };
    tried = false;
    problem = null;
    dialog?.open();
  }

  const inputOf = (x: Form) => ({
    name: x.name.trim(),
    title: x.title.trim(),
    body: x.body.trim() || null,
    trigger: x.trigger as CampaignTrigger,
    reward: rewardFor(x.trigger, x.reward) as CampaignReward,
    trialDays: parseDays(x.days) ?? DEFAULT_DAYS,
    autoRenew: isMove(x.trigger) || (isTrialReward(x.reward) && x.autoRenew),
    repeat: repeatFor(x.trigger, x.repeat) as CampaignRepeat,
    enabled: x.enabled,
    startsAt: fromBerlinInput(x.starts),
    endsAt: fromBerlinInput(x.ends),
    note: x.note.trim() || null,
  });

  function put(r: Campaign) {
    const list = L.data ?? [];
    L.set(list.some((x) => x.id === r.id) ? list.map((x) => (x.id === r.id ? r : x)) : [r, ...list]);
  }

  /** Sends `changes` to a campaign over what it is now. Null, with the list showing theirs, when someone else changed it since. */
  async function change(c: Campaign, changes: Partial<ReturnType<typeof inputOf>>): Promise<Campaign | null> {
    const now = (await gql(CAMPAIGNS, {})).campaigns.find((x) => x.id === c.id);
    if (now && now.updatedAt !== c.updatedAt) {
      put(now);
      return null;
    }
    return (await gql(UPDATE_CAMPAIGN, { id: c.id, input: { ...asInput(now ?? c), ...changes } })).updateCampaign;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (Object.keys(found).length) {
      await Promise.resolve();
      dialog?.element()?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    problem = null;
    try {
      const made = !editing;
      const changes = onlyChanged(inputOf(start), inputOf(f));
      if (editing && !Object.keys(changes).length) return dialog?.close();
      const r = editing ? await change(editing, changes) : (await gql(CREATE_CAMPAIGN, { input: inputOf(f) })).createCampaign;
      if (!r) {
        problem = 'Someone else changed this campaign since you opened it, so nothing was saved. Close this and open it again to see it as it is now.';
        return;
      }
      put(r);
      dialog?.close();
      notify(`${clean(r.name)} ${made ? 'created' : 'saved'}.`);
    } catch (err) {
      problem = campaignMessage(err);
    } finally {
      saving = false;
    }
  }

  async function toggle(c: Campaign, on: boolean) {
    busy = c.id;
    try {
      const r = await change(c, { enabled: on });
      if (!r) return void notify(`Someone else changed ${clean(c.name)} since this page loaded, so it was left as it is. The list shows it as it is now.`, true);
      put(r);
      notify(`${clean(c.name)} ${on ? 'on' : 'off'}.`);
    } catch (err) {
      notify(campaignMessage(err), true);
    } finally {
      busy = null;
    }
  }

  async function remove(c: Campaign) {
    busy = c.id;
    try {
      await gql(DELETE_CAMPAIGN, { id: c.id });
      L.set((L.data ?? []).filter((x) => x.id !== c.id));
      notify(`${clean(c.name)} removed.`);
    } catch (err) {
      notify(campaignMessage(err), true);
    } finally {
      busy = null;
    }
  }
</script>

<svelte:head><title>Campaigns - Admin - cyex.tv</title></svelte:head>

<Gate permission="campaigns.view" any={CAMPAIGN_PERMISSIONS}>
  <Bar title="Campaigns" count={L.data ? `${count(L.data.length)} ${L.data.length === 1 ? 'campaign' : 'campaigns'}` : null}>
    {#snippet actions()}
      {#if mayEdit}<button class="ui-btn primary small" type="button" disabled={!L.data} onclick={() => open(null)}><Icon name="plus" size={15} />New campaign</button>{/if}
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading campaigns…">
    {#snippet children(rows)}
      {#if !rows.length}
        <State title="No campaigns yet">
          A campaign gives people a free subscription trial for something they did, like importing their emotes.
          {#snippet actions()}{#if mayEdit}<button class="ui-btn primary" type="button" onclick={() => open(null)}>New campaign</button>{/if}{/snippet}
        </State>
      {:else}
        <table class="adm-table stack lg">
          <thead>
            <tr>
              <th>Campaign</th>
              <th style="width:80px">State</th>
              <th style="width:164px">Window (Berlin)</th>
              <th style="width:120px">Reward</th>
              <th class="num" style="width:80px">Triggered</th>
              <th class="num" style="width:70px">Started</th>
              <th class="num" style="width:70px">Claimed</th>
              <th style="width:170px"><span class="sr">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each rows as c (c.id)}
              {@const st = campaignState(c)}
              <tr data-row data-item={c.id}>
                <td class="ell pk"><span class="txt"><span class="nm"><bdi>{clean(c.name)}</bdi></span><span class="sub"><bdi>{clean(c.title)}</bdi> · {triggerLabel(c.trigger)}</span></span></td>
                <td data-l="State"><span class="adm-flags"><span class:ok={st === 'Active'}>{st}</span></span></td>
                <td class="dim mono win" data-l="Window">{#each windowParts(c) as part (part)}<span>{part}</span>{/each}</td>
                <td data-l="Reward"><span class="txt"><span>{trialText(c.trialDays)}</span><span class="sub">{rewardSub(c)}</span></span></td>
                <td class="num" data-l="Triggered">{count(c.triggered)}</td>
                <td class="num" data-l="Started">{count(c.started)}</td>
                <td class="num" data-l="Claimed">{count(c.claimed)}</td>
                <td><span class="acts">
                  <input class="ui-switch" type="checkbox" role="switch" aria-label={`${clean(c.name)} on`} checked={c.enabled} disabled={!mayEdit || busy === c.id}
                    onchange={(e) => { const on = e.currentTarget.checked; e.currentTarget.checked = c.enabled; void toggle(c, on); }} />
                  {#if mayEdit}<button class="ui-btn secondary small" type="button" aria-label="Edit {clean(c.name)}" onclick={() => open(c)}>Edit</button>{/if}
                  {#if mayDelete && canDelete(c)}<Confirm small label="Delete" name={clean(c.name)} confirm="Click again to delete" busy={busy === c.id} onconfirm={() => remove(c)} />{/if}
                </span></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/snippet}
  </LoadGate>

  <div class="triggers"><TriggerRules campaigns={L.data ?? []} /></div>

  <Dialog bind:this={dialog} title={editing ? 'Edit campaign' : 'New campaign'} wide class="campaign-dialog" busy={saving} guard={dirty} onsubmit={save}>
    <label class="adm-lv">
      <span class="l">Name<small>For staff</small></span>
      <span class="v"><input class="ui-input" bind:value={f.name} maxlength={NAME_MAX} aria-invalid={errors.name ? 'true' : undefined} />{#if errors.name}<span class="ui-error" role="alert">{errors.name}</span>{/if}</span>
    </label>
    <label class="adm-lv">
      <span class="l">Headline<small>People see this</small></span>
      <span class="v"><input class="ui-input" bind:value={f.title} maxlength={TITLE_MAX} aria-invalid={errors.title ? 'true' : undefined} />{#if errors.title}<span class="ui-error" role="alert">{errors.title}</span>{/if}</span>
    </label>
    <label class="adm-lv">
      <span class="l">Text<small>People see this · {count(f.body.trim().length)} / {BODY_MAX}</small></span>
      <span class="v"><textarea class="ui-input" rows="3" bind:value={f.body} maxlength={BODY_MAX} aria-invalid={errors.body ? 'true' : undefined}></textarea>{#if errors.body}<span class="ui-error" role="alert">{errors.body}</span>{/if}</span>
    </label>
    <label class="adm-lv">
      <span class="l">Trigger</span>
      <span class="v"><select class="ui-input" bind:value={f.trigger}>{#each TRIGGERS as t (t.value)}<option value={t.value}>{t.label}</option>{/each}</select></span>
    </label>
    <label class="adm-lv">
      <span class="l">Can be claimed</span>
      <span class="v">
        <select class="ui-input" value={repeatFor(f.trigger, f.repeat)} onchange={(e) => (f.repeat = e.currentTarget.value)} disabled={repeatsFor(f.trigger).length < 2} aria-describedby="cp-repeat-hint">{#each repeatsFor(f.trigger) as r (r.value)}<option value={r.value}>{r.label}</option>{/each}</select>
        <span class="ui-hint" id="cp-repeat-hint">{f.trigger === 'RULES' ? repeatOf(f.repeat).hint : isMove(f.trigger) ? 'One claim per account.' : 'An import counts once: one claim per account.'}</span>
      </span>
    </label>
    <label class="adm-lv">
      <span class="l">Reward</span>
      <span class="v">
        <select class="ui-input" value={reward} onchange={(e) => (f.reward = e.currentTarget.value)} disabled={isMove(f.trigger)} aria-describedby="cp-reward-hint">{#each REWARDS as r (r.value)}<option value={r.value}>{r.label}</option>{/each}</select>
        <span class="ui-hint" id="cp-reward-hint">{isMove(f.trigger) ? 'Free days at Stripe, on top of the time they have. A subscription at Polar moves with them.' : rewardOf(reward).hint}</span>
      </span>
    </label>
    <label class="adm-lv">
      <span class="l">{isTrialReward(reward) ? 'Trial days' : 'Days'}<small>1 to {count(daysMax(f))}</small></span>
      <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={f.days} aria-invalid={errors.days ? 'true' : undefined} />{#if errors.days}<span class="ui-error" role="alert">{errors.days}</span>{/if}</span>
    </label>
    {#if isTrialReward(reward) && !isMove(f.trigger)}
    <div class="adm-lv">
      <span class="l">Renewal</span>
      <span class="v">
        <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" bind:checked={f.autoRenew} aria-describedby="cp-renew-hint" />Renew after the trial</label>
        <span class="ui-hint" id="cp-renew-hint">Off: the trial ends without a charge. People can turn renewal on themselves.</span>
      </span>
    </div>
    {/if}
    <div class="adm-lv">
      <span class="l">Status</span>
      <span class="v"><label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" bind:checked={f.enabled} />Active</label></span>
    </div>
    <div class="adm-lv">
      <label class="l" for="{dateId}-starts">Starts<small>Berlin time</small></label>
      <span class="v"><DateInput id="{dateId}-starts" class="ui-input" type="datetime-local" bind:value={f.starts} aria-invalid={errors.starts ? 'true' : undefined} />{#if errors.starts}<span class="ui-error" role="alert">{errors.starts}</span>{/if}</span>
    </div>
    <div class="adm-lv">
      <label class="l" for="{dateId}-ends">Ends<small>Berlin time · empty: no end</small></label>
      <span class="v"><DateInput id="{dateId}-ends" class="ui-input" type="datetime-local" bind:value={f.ends} aria-invalid={errors.ends ? 'true' : undefined} />{#if errors.ends}<span class="ui-error" role="alert">{errors.ends}</span>{/if}</span>
    </div>
    <label class="adm-lv">
      <span class="l">Note<small>Staff only · {count(f.note.trim().length)} / {NOTE_MAX}</small></span>
      <span class="v"><textarea class="ui-input" rows="2" bind:value={f.note} maxlength={NOTE_MAX} aria-invalid={errors.note ? 'true' : undefined}></textarea>{#if errors.note}<span class="ui-error" role="alert">{errors.note}</span>{/if}</span>
    </label>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Saving…' : editing ? 'Save' : 'Create campaign'}</button>
    {/snippet}
  </Dialog>
</Gate>

<style>
  .stack { table-layout: fixed; }
  .triggers { margin-top: 32px; }
  .txt { display: grid; line-height: 1.25; min-width: 0; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  .pk { font-weight: 600; }
  .dim { color: var(--dim); }
  .mono { font-family: var(--font-mono); font-size: var(--t-fine); }
  /* The window is two lines, start then end; neither breaks inside. */
  .win { line-height: 1.3; }
  .win span { display: block; white-space: nowrap; }
  /* From the left, so the switch and buttons line up down the column. */
  .acts { display: flex; align-items: center; justify-content: flex-start; gap: 8px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .ui-check { display: flex; align-items: center; gap: 8px; min-height: 32px; font-size: var(--t-small); }
  .adm-lv .v .ui-input { flex: 1 1 180px; min-width: 0; }
  .adm-lv .v .ui-input.adm-num { flex: 0 1 96px; }
  .adm-lv .v .ui-error, .adm-lv .v .ui-hint { flex-basis: 100%; }
  textarea.ui-input { resize: vertical; min-height: 56px; }
  :global(.campaign-dialog.ui-dialog) { width: min(640px, calc(100vw - 24px)); }
  .adm-lv .v :global(.di) { flex: 1 1 180px; min-width: 0; }
</style>
