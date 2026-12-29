<script lang="ts">
  // The permissions dialog for an account editor (ADR 0014): which sets they may edit (a dropdown:
  // all, new ones included, or a few; left out when `sets` is null), "Admin" (every permission,
  // set apart in its own panel), then one column of categories: each a heading (its icon and a
  // tri-state tickbox for the group) beside its permissions, one row each with a plain line of
  // what it lets them do. The exact rule behind a permission is a tooltip on its help mark (hover
  // or tap; at once when its tickbox has keyboard focus) and is read out as the box's
  // description. The footer counts what is ticked. On phones it is a full-height sheet whose
  // body scrolls and whose footer stays put. Adding someone and changing an editor open the same
  // dialog; Save applies at once (no invitation step).
  //   <EditorDialog bind:this={d} held={held} mine={scope} sets={sets} onsave={...} />
  // With `staff` what they can't grant is left out: the billing permissions, which only the owner gives. An
  // editor who has one keeps it, shown ticked.
  //   d.open(account, { permissions, scope }, 'add' | 'edit')
  // Adding starts from a person picked in a search; the dialog never asks who.
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean } from '$lib/format';
  import type { EditorPermission } from '$lib/gql/graphql';
  import SetScopePicker from './SetScopePicker.svelte';
  import { ALL_SETS, GROUPS, PERMISSIONS, grantable, setAll, setGroup, toggle, triState, type Scope } from './editors';

  type Who = { id: string; displayName: string; avatar?: string | null };
  type SetOption = { id: string; name: string; kind?: string };

  let {
    held,
    mine = ALL_SETS,
    sets,
    staff = false,
    onsave,
    describe,
  }: {
    /** The permissions the caller may grant on this account. */
    held: ReadonlySet<EditorPermission>;
    /** The sets the caller may grant; a limited manager can't hand out "All sets". */
    mine?: Scope;
    /** The account's sets, for the "Sets they can edit" dropdown; null leaves the dropdown out (and the sets as they are). */
    sets: readonly SetOption[] | null;
    /** Staff manage this account's editors, not its owner or another editor. */
    staff?: boolean;
    onsave: (who: Who, permissions: EditorPermission[], scope: Scope) => Promise<void>;
    /** A failed save as a sentence shown in the dialog. */
    describe: (e: unknown) => string;
  } = $props();

  let dialog: HTMLDialogElement;
  let who = $state<Who | null>(null);
  let mode = $state<'add' | 'edit'>('add');
  let picked = $state<EditorPermission[]>([]);
  let scope = $state<Scope>(ALL_SETS);
  let setsOpen = $state(false);
  let busy = $state(false);
  let problem = $state('');

  const offer = $derived(grantable(held));
  const admin = $derived(triState(picked, offer));
  /** How many of the permissions on offer are ticked, for the footer. */
  const ticked = $derived(offer.filter((p) => picked.includes(p.key)).length);
  const groupOffer = (g: (typeof GROUPS)[number]) => g.items.filter((p) => held.has(p.key));
  const groups = $derived(
    staff ? GROUPS.map((g) => ({ ...g, items: g.items.filter((p) => held.has(p.key) || picked.includes(p.key)) })).filter((g) => g.items.length) : GROUPS,
  );

  export function open(account: Who, start: { permissions: readonly EditorPermission[]; scope: Scope }, as: 'add' | 'edit') {
    who = account;
    mode = as;
    picked = [...start.permissions];
    scope = mine.all ? start.scope : start.scope.all ? { all: false, ids: [] } : start.scope;
    setsOpen = false;
    problem = '';
    hover = focused = pinned = hushed = null;
    dialog.showModal();
  }

  const scopeOk = $derived(scope.all || scope.ids.length > 0);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!who || busy || !picked.length || !scopeOk) return;
    busy = true;
    problem = '';
    try {
      await onsave(who, picked, scope);
      dialog.close();
    } catch (err) {
      problem = describe(err);
    } finally {
      busy = false;
    }
  }

  // Tab wraps around inside the dialog (the sets dropdown keeps Esc to itself while it is open).
  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && shown && hushed !== shown && !setsOpen) {
      // Esc puts a tooltip away first (WCAG 1.4.13); the next Esc closes the dialog.
      e.preventDefault();
      e.stopPropagation();
      hushed = shown;
      return;
    }
    if (e.key !== 'Tab') return;
    const items = [...dialog.querySelectorAll<HTMLElement>('button:not([disabled]):not([tabindex="-1"]), input:not([disabled]), a[href]')].filter((el) => el.offsetParent !== null);
    if (!items.length) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  // Whose tooltip is up: the help mark under the pointer (after the usual delay), the row whose
  // tickbox has keyboard focus, or the one tapped (touch has no hover). Esc puts it away.
  let hover = $state<string | null>(null);
  let focused = $state<string | null>(null);
  let pinned = $state<string | null>(null);
  let hushed = $state<string | null>(null);
  const shown = $derived(pinned ?? focused ?? hover);
  function tipFocus(e: FocusEvent, key: string) {
    let keyboard = true;
    try {
      keyboard = (e.target as HTMLElement).matches(':focus-visible');
    } catch {
      // An engine without :focus-visible: treat focus as the keyboard's.
    }
    if (keyboard) focused = key;
    if (hushed !== key) hushed = null;
  }
  function tipBlur() {
    focused = null;
    pinned = null;
  }
  function tipTap(key: string) {
    pinned = pinned === key ? null : key;
    hushed = null;
  }
  function cancel(e: Event) {
    // A save is on its way: closing now would hide whether it worked. Wait for the answer.
    if (busy) {
      e.preventDefault();
      return;
    }
    // Esc while the sets dropdown is open closes only the dropdown.
    if (setsOpen) e.preventDefault();
  }
</script>

<dialog class="ui-dialog perms-dialog" bind:this={dialog} aria-labelledby="ed-title" oncancel={cancel} onkeydown={keydown}
  onpointerdown={(e) => { if (pinned && !(e.target as HTMLElement).closest('.help')) pinned = null; }}
  onclose={() => { who = null; setsOpen = false; }}>
  <form onsubmit={submit} novalidate>
    <div class="head">
      {#if who}<Avatar src={who.avatar} name={who.displayName} size={28} tone="tool" />{/if}
      <h2 id="ed-title">{#if who}Permissions for <bdi>{clean(who.displayName)}</bdi>{/if}</h2>
      <button class="ui-icon close" type="button" aria-label="Close" disabled={busy} onclick={() => dialog.close()}><Icon name="x" size={18} /></button>
    </div>
    <div class="body">
      {#if sets}
        <div class="sets">
          <span class="ui-label" id="ed-sets-label">Sets they can edit</span>
          <SetScopePicker bind:scope bind:open={setsOpen} {mine} {sets} labelledby="ed-sets-label" />
          <span class="ui-hint">{scope.all ? 'Every set, and any set made later.' : 'Only these sets; they can’t make new ones.'}</span>
        </div>
      {/if}

      <label class="admin" class:on={admin === 'all'}>
        <input type="checkbox" checked={admin === 'all'} indeterminate={admin === 'some'} disabled={!offer.length}
          onchange={(e) => (picked = setAll(e.currentTarget.checked, offer, picked))} aria-describedby="ed-admin-hint" />
        <Icon name="shield" size={16} />
        <span class="admin-text">
          <span class="name">Admin</span>
          <span class="ui-hint" id="ed-admin-hint">{held.size < PERMISSIONS.length ? 'Every permission you can grant' : 'Every permission on this account'}</span>
        </span>
      </label>

      <div class="cats">
        {#each groups as g, gi (g.label)}
          {@const gOffer = groupOffer(g)}
          {@const gState = triState(picked, gOffer)}
          <div class="cat" role="group" aria-labelledby="ed-cat-{gi}">
            <label class="cat-head" class:off={!gOffer.length}>
              <input type="checkbox" checked={gState === 'all'} indeterminate={gState === 'some'} disabled={!gOffer.length}
                onchange={(e) => (picked = setGroup(picked, g, held, e.currentTarget.checked))} />
              <Icon name={g.icon} size={16} />
              <span id="ed-cat-{gi}">{g.label}</span>
            </label>
            <div class="rows">
              {#each g.items as p (p.key)}
                {@const can = held.has(p.key)}
                {@const on = picked.includes(p.key)}
                <div class="perm" class:off={!can} class:tip-up={shown === p.key && hushed !== p.key} class:tip-now={(pinned === p.key || focused === p.key) && hushed !== p.key}>
                  <label>
                    <input type="checkbox" checked={on} disabled={!can}
                      onchange={(e) => (picked = toggle(picked, p.key, e.currentTarget.checked))}
                      onfocus={(e) => tipFocus(e, p.key)} onblur={tipBlur}
                      aria-describedby="ed-line-{p.key} ed-tip-{p.key}" />
                    <span class="name">{p.label}</span>
                  </label>
                  <button class="help" type="button" tabindex="-1" aria-hidden="true"
                    onpointerenter={() => { hover = p.key; if (hushed !== p.key) hushed = null; }}
                    onpointerleave={() => { if (hover === p.key) hover = null; }}
                    onclick={() => tipTap(p.key)}><Icon name="help" size={14} /></button>
                  <p class="line" id="ed-line-{p.key}">{can ? p.line : staff ? 'Only the account’s owner gives this one.' : 'You don’t hold this one, so you can’t grant it.'}</p>
                  <span class="tip" role="tooltip" id="ed-tip-{p.key}">{p.detail}</span>
                </div>
              {/each}
              {#if g.needsAllSets}
                <!-- Its line is always there (hidden when it doesn't apply), so the dialog never grows. -->
                <p class="ui-hint warn" class:idle={scope.all || !g.items.some((p) => picked.includes(p.key))}>Needs “All sets”: with only some sets these do nothing.</p>
              {/if}
            </div>
          </div>
        {/each}
      </div>

      <!-- One line, always in place: the first thing that stops saving, else nothing. -->
      <div class="status" aria-live="polite">
        {#if problem}<p class="ui-error" role="alert">{problem}</p>
        {:else if !scopeOk}<p class="ui-hint">Select at least one set.</p>
        {:else if !picked.length}<p class="ui-hint">Select at least one permission{mode === 'edit' ? ', or remove this editor' : ''}.</p>{/if}
      </div>
    </div>
    <footer>
      <span class="summary" class:none={!ticked}>{ticked} of {offer.length} permission{offer.length === 1 ? '' : 's'}</span>
      <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => dialog.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={busy || !picked.length || !scopeOk}>
        {busy ? 'Saving…' : mode === 'add' ? 'Add editor' : 'Save'}
      </button>
    </footer>
  </form>
</dialog>

<style>
  .perms-dialog { width: min(640px, calc(100vw - 24px)); }
  .perms-dialog form { max-height: calc(100dvh - 48px); grid-template-rows: auto minmax(0, 1fr) auto; }
  .head { display: flex; align-items: center; gap: 10px; min-width: 0; padding: 12px 12px 0 16px; }
  .head h2 { flex: 1; min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-h3); line-height: 1.3; }
  .close { flex: none; }
  .perms-dialog .body { gap: 12px; padding: 12px 16px 14px; overflow-y: auto; overscroll-behavior: contain; }
  p { margin: 0; }
  input[type='checkbox'] { flex: none; width: 16px; height: 16px; margin: 0; accent-color: var(--primary); cursor: pointer; }
  input[type='checkbox']:disabled { cursor: default; }
  input[type='checkbox']:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }

  .sets { display: grid; gap: 6px; }

  /* Admin: its own panel, apart from the categories. */
  .admin { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 6px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); color: var(--muted); cursor: pointer; }
  .admin.on { color: var(--text); }
  .admin-text { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 10px; min-width: 0; }
  .admin .name { color: var(--text); font-size: var(--t-small); font-weight: 600; }
  .admin:has(input:disabled) { cursor: default; }

  /* One column of categories: the heading on the left, its permissions beside it, hairlines between. */
  .cats { display: grid; }
  .cat { display: grid; grid-template-columns: 216px minmax(0, 1fr); gap: 0 12px; padding: 8px 0; border-top: 1px solid var(--border); }
  .cat:last-child { border-bottom: 1px solid var(--border); }
  .cat-head { display: flex; align-items: center; gap: 8px; align-self: start; min-height: 24px; color: var(--muted); font-size: var(--t-small); font-weight: 600; cursor: pointer; }
  .cat-head > :global(svg) { flex: none; color: var(--dim); }
  .cat-head.off { color: var(--dim); cursor: default; }
  .rows { display: grid; gap: 6px; min-width: 0; }

  .perm { position: relative; display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; column-gap: 6px; font-size: var(--t-small); }
  .perm label { display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 24px; cursor: pointer; }
  .perm .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .perm .line { grid-column: 1 / -1; padding-left: 26px; color: var(--dim); font-size: var(--text-hint); line-height: 1.4; }
  .perm.off label { cursor: default; }
  .perm.off .name { color: var(--dim); }
  .help { display: inline-grid; place-items: center; width: 24px; height: 24px; padding: 0; border: 0; border-radius: var(--radius-btn); background: none; color: var(--dim); cursor: help; }
  .help:hover, .perm.tip-up .help { color: var(--text); }
  .warn { padding-left: 26px; color: var(--yellow); line-height: 1.35; }
  .warn.idle { visibility: hidden; }
  .status { display: grid; min-height: 1.4em; }

  .perms-dialog footer { align-items: center; }
  .summary { margin-right: auto; color: var(--muted); font-size: var(--t-small); font-variant-numeric: tabular-nums; }
  .summary.none { color: var(--dim); }

  /* The tooltip sits above its row, from the help mark's side (so it never makes the dialog scroll):
     after the usual delay on hover, at once on keyboard focus or a tap. */
  .tip { position: absolute; right: 0; bottom: calc(100% + 4px); z-index: var(--z-tip); width: max-content; max-width: min(300px, 100%); padding: 6px 9px;
    border: 1px solid var(--border-strong); border-radius: var(--radius-btn); background: var(--elevated-2); color: var(--text);
    box-shadow: var(--shadow-pop); font-size: 12px; line-height: 1.4; font-weight: 400; white-space: normal;
    opacity: 0; transform: translateY(2px); pointer-events: none; transition: opacity var(--fast), transform var(--fast); }
  .perm.tip-up .tip { opacity: 1; transform: none; transition-delay: var(--delay-tip, .4s); }
  .perm.tip-now .tip { transition-delay: 0s; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .tip { transform: none; transition: opacity var(--fast); } }
  :global(html[data-input='touch']) .perm label, :global(html[data-input='touch']) .cat-head { min-height: 44px; }
  :global(html[data-input='touch']) .help { width: 44px; height: 44px; margin: -10px -10px -10px 0; }

  /* Phones: a full-height sheet; the body scrolls, the footer stays at the bottom. Each category's
     heading sits above its permissions. */
  @media (max-width: 639.98px) {
    .perms-dialog { width: 100vw; max-width: 100vw; height: 100dvh; max-height: 100dvh; margin: 0; inset: 0; border: 0; border-radius: 0; }
    .perms-dialog form { height: 100%; max-height: 100dvh; }
    .head { padding-top: max(12px, env(safe-area-inset-top)); }
    .perms-dialog footer { padding-bottom: max(12px, env(safe-area-inset-bottom)); }
    .cat { grid-template-columns: minmax(0, 1fr); gap: 2px; }
  }
</style>
