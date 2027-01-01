<script lang="ts" module>
  import type { SetMenuQuery } from '$lib/gql/graphql';
  // What the menu learned per set, for 30 seconds: opening it again is instant.
  const known = new Map<string, { at: number; data: SetMenuQuery }>();
  export type SetChange = { kind: 'active' | 'deleted'; id: string };
  /** Forget what the menus learned (a set or a grant changed). */
  export function forgetSetMenus() {
    known.clear();
  }
</script>

<script lang="ts">
  import { platformLabel } from '$lib/shell/account';
  // The set menu's host: one per page that shows sets (profile set cards, the browse rail, the set
  // page). It opens the menu (SetMenu) for a set at a point or under an element, asks the API what
  // you may do there, and runs what is picked: Copy link, Copy set ID,
  // Set active on a channel, Open the set page, Delete (a dialog that says it can't be undone).
  //   <SetActions bind:this={acts} onchanged={() => reload()} />
  //   acts.open(set, event)  or  acts.open(set, buttonElement)
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { ApiError, gql } from '$lib/api';
  import { copy } from '$lib/clipboard.svelte';
  import { target as store } from '$lib/components/browse/target.svelte';
  import { clean, iso } from '$lib/format';
  import { SET_MENU, DELETE_SET, UPDATE_CHANNEL } from '$lib/queries';
  import { canAny } from '$lib/tool/can-any';
  import { session } from '$lib/tool/session.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import SetMenu from './SetMenu.svelte';
  import { menuRights, setLink, type MenuRights, type MenuSet, type SetAction } from './set-menu';

  type Props = {
    here?: 'page' | null;
    onchanged?: (change: SetChange) => void;
  };
  let { here = null, onchanged }: Props = $props();

  let menu = $state<{ set: MenuSet; x: number; y: number; origin: HTMLElement | null; button: HTMLElement | null } | null>(null);
  let rights = $state<MenuRights | null>(null);
  let asked = 0;

  /** Whether `set`'s menu was opened by its ⋯ button (its aria-expanded). */
  export const openFor = (id: string) => !!menu?.button && menu.set.id === id;

  /** Opens the menu for `set`: at the pointer for a mouse event, under `at` for an element. The ⋯ button that opened it closes it again. */
  export function open(set: MenuSet, at: MouseEvent | HTMLElement) {
    const button = at instanceof HTMLElement && at.getAttribute('aria-haspopup') === 'menu' ? at : null;
    if (button && menu?.button === button) return close(false);
    let x: number, y: number, origin: HTMLElement | null;
    if (at instanceof HTMLElement) {
      const r = at.getBoundingClientRect();
      x = r.left;
      y = r.bottom + 4;
      origin = at;
    } else {
      // A keyboard context-menu event has no pointer: under its target then.
      const t = at.currentTarget instanceof HTMLElement ? at.currentTarget : null;
      if (at.clientX === 0 && at.clientY === 0 && t) {
        const r = t.getBoundingClientRect();
        x = r.left + 8;
        y = r.bottom;
      } else {
        x = at.clientX;
        y = at.clientY;
      }
      origin = t ?? (document.activeElement as HTMLElement | null);
    }
    menu = { set, x, y, origin, button };
    rights = null;
    void learn(set);
  }

  async function learn(set: MenuSet) {
    const me = session.me?.id;
    if (!me) return;
    const mine = ++asked;
    const staff = canAny('sets.edit_any', 'sets.delete');
    const hit = known.get(set.id);
    if (hit && Date.now() - hit.at < 30_000) {
      rights = menuRights(set, hit.data, me, staff);
      return;
    }
    try {
      const data = await gql(SET_MENU, { id: set.id });
      known.set(set.id, { at: Date.now(), data });
      if (mine === asked && menu?.set.id === set.id) rights = menuRights(set, data, me, staff);
    } catch {
      if (mine === asked && menu?.set.id === set.id) rights = menuRights(set, null, me, staff);
    }
  }

  function close(refocus: boolean) {
    const origin = menu?.origin;
    menu = null;
    if (refocus) origin?.focus({ preventScroll: true });
  }

  async function act(a: SetAction) {
    if (!menu) return;
    const { set, origin } = menu;
    close(a.kind === 'copy' || a.kind === 'copy-id' || a.kind === 'active');
    switch (a.kind) {
      case 'copy': {
        const ok = await copy(setLink(page.url.origin, set.id));
        notify(ok ? 'Set link copied.' : 'Couldn’t copy the link.', !ok);
        return;
      }
      case 'copy-id': {
        const ok = await copy(set.id);
        notify(ok ? 'Set ID copied.' : 'Couldn’t copy the ID.', !ok);
        return;
      }
      case 'active':
        try {
          await gql(UPDATE_CHANNEL, { platform: a.platform as 'TWITCH' | 'KICK', id: a.platformChannelId, input: { activeSetId: set.id } });
          known.clear();
          // The tiles mark the emotes of your active set: read again which one that is.
          if (store.sets) void store.refresh();
          notify(`${iso(set.name)} is now the active set for ${a.login} on ${platformLabel(a.platform)}.`);
          onchanged?.({ kind: 'active', id: set.id });
        } catch (err) {
          notify(err instanceof ApiError && err.message ? err.message : 'Couldn’t update the active set. Try again.', true);
        }
        return;
      case 'page':
        void goto(`/sets/${encodeURIComponent(set.id)}`);
        return;
      case 'delete':
        removing = { set, origin };
        removeError = '';
        removeDialog?.showModal();
        return;
    }
  }

  // ---- Delete: a dialog, since it can't be undone.
  let removeDialog = $state<HTMLDialogElement>();
  let removing = $state<{ set: MenuSet; origin: HTMLElement | null } | null>(null);
  let removeBusy = $state(false);
  let removeError = $state('');
  async function confirmRemove() {
    if (!removing || removeBusy) return;
    removeBusy = true;
    removeError = '';
    const { set } = removing;
    try {
      await gql(DELETE_SET, { id: set.id });
      known.delete(set.id);
      if (store.sets) void store.refresh();
      removeDialog?.close();
      notify(`${iso(set.name)} deleted.`);
      onchanged?.({ kind: 'deleted', id: set.id });
    } catch (err) {
      removeError =
        err instanceof ApiError && err.code === 'set_in_use'
          ? 'This set is active on a channel. Switch that channel to another set before deleting this one.'
          : err instanceof ApiError && err.message
            ? err.message
            : 'Couldn’t delete the set. Try again.';
    } finally {
      removeBusy = false;
    }
  }
  const refocus = (o: HTMLElement | null | undefined) => o?.isConnected && o.focus({ preventScroll: true });
</script>

{#if menu}
  <SetMenu set={menu.set} x={menu.x} y={menu.y} {rights} signedIn={!!session.me} {here} onaction={act} onclose={close} />
{/if}

<dialog class="ui-dialog small-dialog" bind:this={removeDialog} aria-labelledby="del-title" onclose={() => { refocus(removing?.origin); removing = null; }}>
  {#if removing}
    <form method="dialog" onsubmit={(e) => { e.preventDefault(); void confirmRemove(); }}>
      <div class="body">
        <h2 id="del-title">Delete <bdi>{clean(removing.set.name)}</bdi>?</h2>
        <p class="ui-hint">{removing.set.kind === 'PERSONAL' && !removing.set.isExtra ? 'A new, empty personal set takes its place; the emotes themselves remain. This can’t be undone.' : 'The emotes themselves won’t be deleted, only this set. This can’t be undone.'}</p>
        {#if removeError}<p class="ui-error" role="alert">{removeError}</p>{/if}
      </div>
      <footer>
        <button class="ui-btn secondary" type="button" disabled={removeBusy} onclick={() => removeDialog?.close()}>Cancel</button>
        <button class="ui-btn danger" type="submit" disabled={removeBusy}>{removeBusy ? 'Deleting…' : 'Delete set'}</button>
      </footer>
    </form>
  {/if}
</dialog>

<style>
  .small-dialog { width: min(440px, calc(100vw - 24px)); }
  /* The same title and line sizes on every page (the public set page has no tool page around it). */
  .small-dialog h2 { margin: 0; font-size: var(--t-ui, 16px); font-weight: 600; line-height: 1.35; }
  .small-dialog p { margin: 0; font-size: var(--t-small); line-height: 1.45; }
  h2 bdi { overflow: hidden; text-overflow: ellipsis; }
</style>
