<script lang="ts">
  // Admin: the picture files takedowns blocked from being uploaded as an emote, newest first
  // (emotes.blocks_view). Unblock (emotes.blocks_lift) asks first and takes a reason for the audit log: the
  // file can be uploaded again, what was taken down stays down. A file is found by its hash, which is the
  // folder in its CDN address. The search and the page (?q= ?page=) live in the address.
  import { goto } from '$app/navigation';
  import { page as route } from '$app/state';
  import { onDestroy } from 'svelte';
  import { gql } from '$lib/api';
  import AccountLink from '$lib/admin/AccountLink.svelte';
  import { blockReason, fileHash } from '$lib/admin/blocked-files';
  import { pageRange } from '$lib/admin/shop-orders';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime, iso } from '$lib/format';
  import type { BlockedEmoteFilesQuery } from '$lib/gql/graphql';
  import { BLOCKED_EMOTE_FILES, LIFT_EMOTE_FILE_BLOCK } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import ReasonDialog from '$lib/tool/ReasonDialog.svelte';
  import { can } from '$lib/tool/session.svelte';

  type Row = BlockedEmoteFilesQuery['blockedEmoteFiles']['items'][number];
  const PER = 50;
  // The loader starts with the page, before the gate decides: without the permission it asks for nothing.
  const view = $derived(can('emotes.blocks_view'));
  const mayLift = $derived(can('emotes.blocks_lift'));
  const q = $derived(route.url.searchParams.get('q')?.trim() ?? '');
  const hash = $derived(fileHash(q));
  const pageNo = $derived(Math.max(1, Math.floor(Number(route.url.searchParams.get('page')) || 1)));
  function go(to: { q?: string; page?: number }) {
    const p = new URLSearchParams();
    const text = to.q ?? q;
    if (text) p.set('q', text);
    if (to.page && to.page > 1) p.set('page', String(to.page));
    return goto(p.size ? `?${p}` : route.url.pathname, { replaceState: true, keepFocus: true, noScroll: true });
  }

  const L = loader(async ({ fetch }) =>
    !view || (q && !hash) ? { items: [] as Row[], total: 0 } : (await gql(BLOCKED_EMOTE_FILES, { sha256: hash, page: pageNo, perPage: PER }, fetch)).blockedEmoteFiles,
  );

  // The search goes into the address a moment after the typing stops.
  // svelte-ignore state_referenced_locally
  let typed = $state(q);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));
  function search() {
    clearTimeout(timer);
    timer = setTimeout(() => void go({ q: typed.trim() }), 250);
  }

  const short = (r: Row) => (r.sha256 ? r.sha256.slice(0, 12) : 'No hash');
  let asked = $state<Row | null>(null);
  let dialog: ReturnType<typeof ReasonDialog>;
  function ask(r: Row) {
    asked = r;
    dialog.open();
  }
  async function lift(reason: string) {
    if (!asked) return;
    try {
      const { liftEmoteFileBlock } = await gql(LIFT_EMOTE_FILE_BLOCK, { id: asked.id, reason: reason || null });
      notify(liftEmoteFileBlock ? 'Unblocked. The file can be uploaded again.' : 'This file wasn’t blocked any more.');
    } catch (err) {
      fail(err);
      throw err;
    } finally {
      await L.reload();
    }
  }
</script>

<svelte:head><title>Blocked files - Admin - cyex.tv</title></svelte:head>

<Gate permission="emotes.blocks_view">
  <Bar title="Blocked files" count={L.data && !q ? `${count(L.data.total)} ${L.data.total === 1 ? 'file' : 'files'}` : null}>
    {#snippet tools()}
      <label class="adm-find grow">
        <Icon name="search" size={15} />
        <span class="sr-only">Find a file by its CDN address or hash</span>
        <input class="ui-input" type="search" bind:value={typed} oninput={search} placeholder="CDN address or SHA-256…" autocomplete="off" spellcheck="false" maxlength="300" />
      </label>
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading blocked files…">
    {#snippet children(r)}
      {#if !r.items.length}
        {#if q && !hash}
          <State title="No file hash in that.">Paste the picture’s address on the CDN, or its SHA-256 (64 digits and letters from a to f).</State>
        {:else if q}
          <State title="This file isn’t blocked.">One that looks the same may be: near copies of a blocked picture are refused too.</State>
        {:else}
          <State title={pageNo > 1 ? 'No files on this page.' : 'No blocked files.'}>
            {pageNo > 1 ? '' : 'Taking an emote down blocks its picture file, and it is listed here.'}
            {#snippet actions()}{#if pageNo > 1}<button class="ui-btn secondary" type="button" onclick={() => go({ page: 1 })}>First page</button>{/if}{/snippet}
          </State>
        {/if}
      {:else}
        {@const rg = pageRange(pageNo, PER, r.total, r.items.length)}
        <table class="adm-table stack" aria-busy={L.loading}>
          <thead><tr><th>File</th><th>Emote</th><th>Reason</th><th>Blocked</th><th>By</th>{#if mayLift}<th><span class="sr-only">Actions</span></th>{/if}</tr></thead>
          <tbody>
            {#each r.items as b (b.id)}
              <tr>
                <td class="pk lead mono" title={b.sha256 ?? 'An old entry that only knows how the picture looks'}>{short(b)}</td>
                <td data-l="Emote">{#if b.emoteId}<a href="/emotes/{encodeURIComponent(b.emoteId)}"><bdi>{clean(b.emoteName) || 'Unnamed'}</bdi></a>{:else}Gone{/if}</td>
                <td data-l="Reason" class="reason"><bdi>{clean(blockReason(b.reason))}</bdi></td>
                <td data-l="Blocked" class="mono when">{dateTime(b.createdAt)}</td>
                <td data-l="By">{#if b.createdBy}<AccountLink id={b.createdBy.id} name={b.createdBy.displayName} />{:else}Unknown{/if}</td>
                {#if mayLift}<td class="act"><button class="ui-btn secondary small" type="button" aria-label="Unblock {short(b)}{b.emoteName ? ` (${iso(b.emoteName)})` : ''}" onclick={() => ask(b)}>Unblock</button></td>{/if}
              </tr>
            {/each}
          </tbody>
        </table>
        {#if rg.pages > 1}
          <nav class="adm-pager" aria-label="Pages">
            <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1} onclick={() => go({ page: pageNo - 1 })}><Icon name="chevron-left" size={14} />Previous</button>
            <span>{count(rg.from)}-{count(rg.to)} of {count(r.total)}</span>
            <button class="ui-btn secondary small" type="button" disabled={pageNo >= rg.pages} onclick={() => go({ page: pageNo + 1 })}>Next<Icon name="chevron-right" size={14} /></button>
          </nav>
        {/if}
      {/if}
    {/snippet}
  </LoadGate>
</Gate>

<ReasonDialog
  bind:this={dialog}
  title={asked?.emoteName ? `Unblock the file of ${clean(asked.emoteName)}` : 'Unblock this file'}
  hint="The same picture can be uploaded as an emote again. Emotes that were taken down stay down. Recorded in the audit log."
  action="Unblock"
  optional
  max={500}
  onsubmit={lift}
/>

<style>
  .reason { overflow-wrap: anywhere; }
  .when { white-space: nowrap; }
  .act { text-align: right; width: 1%; white-space: nowrap; }
</style>
