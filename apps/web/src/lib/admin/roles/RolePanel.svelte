<script lang="ts">
  import Name from '$lib/components/Name.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import { clean, count } from '$lib/format';
  import type { RoleFieldsFragment, RoleLimitFieldsFragment } from '$lib/gql/graphql';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { dot } from '$lib/admin/role-color';
  import { amount, info, overrides } from '$lib/admin/role-limits';
  import { BUILT_IN } from './built-in';

  type Group = { label: string; n: number; of: number; names: string };
  let { r, held, permissionCount, allowGroups, denyGroups, mayLimits, mayHolders, panelLimits, panelLimitsFailed, holders, editLimitsOnly, why, onclose, onedit, onremove, locking, onlock }: {
    r: RoleFieldsFragment;
    held: Set<string>;
    permissionCount: number;
    allowGroups: Group[];
    denyGroups: Group[];
    mayLimits: boolean;
    mayHolders: boolean;
    panelLimits: RoleLimitFieldsFragment[] | null;
    panelLimitsFailed: boolean;
    holders: number | null;
    editLimitsOnly: boolean;
    why: string;
    onclose: () => void;
    onedit: (limitsOnly: boolean) => void;
    onremove: () => void;
    locking: boolean;
    onlock: (locked: boolean) => void;
  } = $props();
  const set = $derived(panelLimits ? overrides(panelLimits) : []);
</script>

  <div class="adm-ip-head">
    <span class="adm-label">Role</span>
    <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={onclose} />
  </div>
  <div class="adm-ip-body">
    <section class="adm-sec">
      <h2 class="adm-name"><bdi><Name value={r.name} /></bdi>{#if dot(r.color)}<i class="cdot" style:background={dot(r.color)} title="Role color {r.color}"></i>{/if}</h2>
      <ul class="adm-flags">
        {#if r.builtIn}<li>{BUILT_IN[r.builtIn]}</li>{/if}
        {#if held.has(r.id) || r.builtIn === 'ROOT'}<li class="on">Yours</li>{/if}
        {#if r.locked && !r.lockable}<li class="inv"><Icon name="lock" size={13} />Locked</li>{/if}
        {#if r.invisible}<li class="inv"><Icon name="eye-off" size={13} />Invisible</li>
        {:else if r.public}<li>On profiles</li>{/if}
      </ul>
      {#if r.description}<p class="desc"><Name value={r.description} /></p>{/if}
      <dl class="adm-kv">
        <dt>Position</dt><dd>{count(r.position)}</dd>
        {#if r.color}<dt>Color</dt><dd class="ui-mono">{r.color}</dd>{/if}
      </dl>
    </section>
    <section class="adm-sec">
      <h3 class="adm-label">Allows<span class="n">{r.builtIn === 'ROOT' ? 'All' : `${count(r.permissions.length)} of ${count(permissionCount)}`}</span></h3>
      {#if r.builtIn === 'ROOT'}
        <p class="desc">All permissions, including future ones.</p>
      {:else if !allowGroups.length}
        <p class="desc">No permissions allowed.</p>
      {:else}
        <dl class="adm-kv perms">
          {#each allowGroups as g (g.label)}
            <dt>{g.label} <span class="adm-num">{count(g.n)}/{count(g.of)}</span></dt>
            <dd class="txt">{g.names}</dd>
          {/each}
        </dl>
      {/if}
    </section>
    {#if r.builtIn !== 'ROOT'}
      <section class="adm-sec">
        <h3 class="adm-label deny">Denies<span class="n">{count(r.denies.length)}</span></h3>
        {#if !denyGroups.length}
          <p class="desc">No permissions denied.</p>
        {:else}
          <dl class="adm-kv perms deny">
            {#each denyGroups as g (g.label)}
              <dt>{g.label} <span class="adm-num">{count(g.n)}/{count(g.of)}</span></dt>
              <dd class="txt">{g.names}</dd>
            {/each}
          </dl>
          <p class="desc">Denied permissions override allows from lower-ranked roles.</p>
        {/if}
      </section>
    {/if}
    {#if r.builtIn === 'USER'}
      <section class="adm-sec">
        <h3 class="adm-label">Limits</h3>
        <p class="desc">Default limits apply to everyone.</p>
      </section>
    {:else if mayLimits}
      <section class="adm-sec">
        <h3 class="adm-label">Limits{#if panelLimits && set.length}<span class="n">{count(set.length)} set</span>{/if}</h3>
        {#if panelLimitsFailed}
          <p class="desc">Couldn’t load this role’s limits.</p>
        {:else if !panelLimits}
          <p class="desc">Loading…</p>
        {:else if !set.length}
          <p class="desc">No custom limits set; defaults apply.</p>
        {:else}
          <dl class="adm-kv">
            {#each set as l (l.key)}<dt>{info(l.key).label}</dt><dd>{amount(l, l.value ?? 0)}</dd>{/each}
          </dl>
        {/if}
      </section>
    {/if}
    <section class="adm-sec">
      <h3 class="adm-label">Members</h3>
      <dl class="adm-kv">
        {#if r.builtIn === 'USER'}
          <dt>Holders</dt><dd class="txt">Everyone</dd>
        {:else if mayHolders}
          <dt>Holders</dt><dd>{holders === null ? '…' : count(holders)}{' '}<a class="txt" href="/admin/entitlements?role={encodeURIComponent(r.id)}">See</a></dd>
        {:else}
          <dt>Holders</dt><dd class="txt">Not shown</dd>
        {/if}
      </dl>
    </section>
    {#if r.lockable}
      <section class="adm-sec">
        <h3 class="adm-label">Lock</h3>
        <label class="lock">
          <span><b>Only I can change this role</b><span class="ui-hint" id="role-lock-hint">Nobody else can edit or delete it, admins included. They can still give it to people and take it away.</span></span>
          <input class="ui-switch" type="checkbox" role="switch" aria-label="Only I can change this role" aria-describedby="role-lock-hint" checked={r.locked} disabled={locking}
            onchange={(e) => { const on = e.currentTarget.checked; e.currentTarget.checked = r.locked; onlock(on); }} />
        </label>
      </section>
    {/if}
    <section class="adm-sec">
      {#if r.editable}
        <div class="adm-acts row">
          <button class="ui-btn secondary small" type="button" onclick={() => onedit(false)}><Icon name="pencil" size={14} />Edit</button>
          {#if !r.builtIn && r.movable}<Confirm small label="Delete" name={clean(r.name)} confirm="Click again to delete" onconfirm={onremove} />{/if}
        </div>
      {:else}
        {#if editLimitsOnly}
          <div class="adm-acts row">
            <button class="ui-btn secondary small" type="button" onclick={() => onedit(true)}><Icon name="pencil" size={14} />Edit limits</button>
          </div>
        {:else}
          <p class="locked"><Icon name="lock" size={14} />{why}</p>
        {/if}
      {/if}
    </section>
  </div>

<style>
  .desc { margin: 0; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; }
  .perms { grid-template-columns: minmax(0, 1fr); }
  .perms dt { padding-bottom: 0; border-bottom: 0; color: var(--text); font-weight: 600; }
  .perms dt .adm-num { margin-left: 6px; font-weight: 500; color: var(--dim); }
  .perms dd { padding-top: 2px; text-align: left; font-weight: 400; font-size: var(--t-fine); line-height: 1.5; color: var(--muted); }
  .lock { display: flex; align-items: center; justify-content: space-between; gap: 16px; cursor: pointer; }
  .lock > span { display: grid; gap: 2px; min-width: 0; font-size: var(--t-small); }
  .lock b { font-weight: 600; }
  .locked { display: flex; gap: 8px; align-items: flex-start; margin: 0; font-size: var(--t-small); color: var(--muted); }
  .locked :global(svg) { flex: none; margin-top: 2px; }

  .inv { display: inline-flex; align-items: center; gap: 4px; }
  .inv :global(svg) { color: var(--dim); }
  .deny, .perms.deny dt { color: var(--red); }
  .perms.deny dd { color: var(--muted); }
  .cdot { display: inline-block; flex: none; width: 10px; height: 10px; border-radius: 50%; margin-left: 6px; }
</style>
