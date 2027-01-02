<script lang="ts">
  // The messages staff sent (users.messages_view), newest first, 50 at a time; with `accountId`
  // only those one account got. A row opens its text and recipients, with when each saw it, and
  // Withdraw with users.messages_withdraw.
  import { untrack } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import LoadMore from '$lib/components/LoadMore.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime } from '$lib/format';
  import type { SentMessageFieldsFragment, StaffMessageRecipientsQuery } from '$lib/gql/graphql';
  import { STAFF_MESSAGES, STAFF_MESSAGE_RECIPIENTS, WITHDRAW_STAFF_MESSAGE } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { PAGE, TONE, appendOlder, fromLine, placesOf } from './messages';

  type Message = SentMessageFieldsFragment;
  type Seen = StaffMessageRecipientsQuery['staffMessageRecipients'];

  let { accountId = null }: { accountId?: string | null } = $props();

  const L = loader(async ({ fetch }) => {
    const items = (await gql(STAFF_MESSAGES, { before: null, accountId }, fetch)).staffMessages;
    return { items: items as Message[], more: items.length >= PAGE };
  });

  let loadingMore = $state(false);
  let moreError = $state('');
  let openId = $state<string | null>(null);
  let seen = $state<Seen | null>(null);
  let seenError = $state('');
  let withdrawing = $state(false);
  /** On the row it happened on, also when another one was opened meanwhile. */
  let withdrawError = $state<{ id: string; text: string } | null>(null);
  let asked = 0;

  /** A message just sent goes on top; the older pages stay as they are. */
  export function add(m: Message) {
    if (!L.data) return void L.reload();
    L.set({ ...L.data, items: [m, ...L.data.items.filter((x) => x.id !== m.id)] });
  }

  // Another account: nothing of the last one stays open.
  $effect(() => {
    void accountId;
    untrack(() => {
      openId = null;
      moreError = '';
    });
  });

  async function showMore() {
    const last = L.data?.items.at(-1);
    if (!last || loadingMore) return;
    const account = accountId;
    loadingMore = true;
    moreError = '';
    try {
      const older = (await gql(STAFF_MESSAGES, { before: last.id, accountId: account })).staffMessages;
      // The list may have gained a sent message or changed account meanwhile.
      if (account === accountId && L.data) L.set({ items: appendOlder(L.data.items, older), more: older.length >= PAGE });
    } catch (e) {
      moreError = e instanceof ApiError ? e.message : 'Couldn’t load more.';
    } finally {
      loadingMore = false;
    }
  }

  async function loadSeen(id: string) {
    const mine = ++asked;
    seen = null;
    seenError = '';
    try {
      const r = (await gql(STAFF_MESSAGE_RECIPIENTS, { id })).staffMessageRecipients;
      if (mine === asked) seen = r;
    } catch (e) {
      if (mine === asked) seenError = e instanceof ApiError ? e.message : 'Couldn’t load the recipients.';
    }
  }

  function toggle(id: string) {
    openId = openId === id ? null : id;
    if (openId) void loadSeen(openId);
  }

  async function withdraw(id: string) {
    if (withdrawing) return;
    withdrawing = true;
    withdrawError = null;
    try {
      // False: someone else took it back first, which ends the same way.
      await gql(WITHDRAW_STAFF_MESSAGE, { id });
      if (L.data) L.set({ ...L.data, items: L.data.items.map((m) => (m.id === id ? { ...m, withdrawnAt: m.withdrawnAt ?? new Date().toISOString() } : m)) });
      notify('Message withdrawn.');
    } catch (e) {
      withdrawError = { id, text: e instanceof ApiError ? e.message : 'Something went wrong. Nothing was changed.' };
    } finally {
      withdrawing = false;
    }
  }
</script>

<LoadGate source={L} label="Loading messages…">
  {#snippet children(d)}
    {#if !d.items.length}
      <State bare title={accountId ? 'No messages sent to them.' : 'No messages yet.'} />
    {:else}
      <ul class="adm-rows" aria-label="Sent messages">
        {#each d.items as m (m.id)}
          {@const open = openId === m.id}
          <li class:warn={m.tone === 'WARNING'}>
            <button class="row" type="button" aria-expanded={open} onclick={() => toggle(m.id)}>
              <span class="ic"><Icon name={m.tone === 'WARNING' ? 'flag' : 'info'} size={16} /></span>
              <span class="what">
                <span class="title" dir="auto">{clean(m.title)}</span>
                <span class="meta">{TONE[m.tone]} · {placesOf(m.types)} · From <bdi>{fromLine(m)}</bdi></span>
                <span class="meta adm-num">{dateTime(m.createdAt)} · {count(m.seenCount)} of {count(m.recipientCount)} seen{m.withdrawnAt ? ` · Withdrawn ${dateTime(m.withdrawnAt)}` : ''}</span>
              </span>
              <span class="chev" class:open><Icon name="chevron-right" size={14} /></span>
            </button>
            {#if open}
              <div class="detail">
                <p class="text" dir="auto">{clean(m.text)}</p>
                {#if seenError}
                  <p class="err" role="alert">{seenError} <button class="ui-btn secondary small" type="button" onclick={() => loadSeen(m.id)}>Try again</button></p>
                {:else if !seen}
                  <p class="ui-hint" role="status">Loading recipients…</p>
                {:else}
                  <ul class="to" aria-label="Recipients">
                    {#each seen as r (r.account.id)}
                      <li>
                        <a href="/admin/users/{encodeURIComponent(r.account.id)}"><Avatar src={r.account.avatar} name={r.account.displayName} size={24} tone="tool" /><bdi>{clean(r.account.displayName)}</bdi></a>
                        <span class="adm-num when">{r.seenAt ? `Seen ${dateTime(r.seenAt)}` : 'Not seen'}</span>
                      </li>
                    {/each}
                  </ul>
                {/if}
                {#if can('users.messages_withdraw') && !m.withdrawnAt}
                  <div class="acts">
                    <Confirm small wide label="Withdraw" confirm="Click again: it disappears from every inbox, banner and pop-up." busy={withdrawing} onconfirm={() => withdraw(m.id)} />
                  </div>
                {/if}
                {#if withdrawError?.id === m.id}<p class="err" role="alert">{withdrawError.text}</p>{/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      {#if d.more || moreError}
        <div class="more"><LoadMore hasMore={d.more} busy={loadingMore} error={moreError} total={d.items.length} onmore={showMore} /></div>
      {/if}
    {/if}
  {/snippet}
</LoadGate>

<style>
  .row { display: flex; align-items: flex-start; gap: 12px; width: 100%; min-height: 64px; padding: 10px 2px; border: 0; background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .row:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { .row:hover { background: var(--row-hover); } }
  .ic { flex: none; display: inline-flex; padding-top: 2px; color: var(--dim); }
  .warn .ic { color: var(--yellow); }
  .what { display: grid; flex: 1; min-width: 0; gap: 2px; }
  .title { font-size: var(--t-small); font-weight: 600; overflow-wrap: anywhere; }
  .meta { font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; }
  .chev { flex: none; display: inline-flex; align-self: center; color: var(--dim); transition: rotate var(--fast); }
  .chev.open { rotate: 90deg; }
  @media (prefers-reduced-motion: reduce) { .chev { transition: none; } }
  .detail { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; padding: 10px 2px 12px 30px; }
  @media (max-width: 639.98px) { .detail { padding-left: 2px; } }
  .text { margin: 0; max-width: 820px; font-size: var(--t-small); line-height: 1.5; white-space: pre-line; overflow-wrap: anywhere; }
  .to { list-style: none; margin: 0; padding: 0; max-height: 320px; overflow-y: auto; overscroll-behavior: contain; border-block: 1px solid var(--border); }
  .to li { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0 12px; min-height: 40px; }
  .to li + li { border-top: 1px solid var(--border); }
  .to a { display: inline-flex; align-items: center; gap: 8px; min-width: 0; min-height: 32px; color: var(--text); font-size: var(--t-small); font-weight: 600; text-decoration: none; overflow-wrap: anywhere; }
  .when { font-size: var(--t-fine); color: var(--muted); }
  .acts { display: flex; }
  .err { margin: 0; font-size: var(--t-small); color: var(--red); overflow-wrap: anywhere; }
  .more { margin-top: 12px; }
</style>
