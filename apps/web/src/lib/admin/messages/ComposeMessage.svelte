<script lang="ts">
  // Write a message to 1 to 100 accounts (users.message): whom, where it shows, tone, title, text
  // and who it is from, with a preview of each chosen place. Sending asks first, naming how many
  // accounts get it. A refused send keeps everything typed; `open()` starts a new one.
  import { tick } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import { lookUp, who } from '$lib/admin/names.svelte';
  import { pastedAccount, searchStaffPeople } from '$lib/admin/people';
  import Avatar from '$lib/components/Avatar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import { clean, count, iso } from '$lib/format';
  import type { AnnouncementType, SentMessageFieldsFragment, StaffMessageTone } from '$lib/gql/graphql';
  import { SEND_STAFF_MESSAGE } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';
  import MessagePreview from './MessagePreview.svelte';
  import { PLACES, RECIPIENTS_MAX, TEXT_MAX, TITLE_MAX, TONE, addRecipients, length, type Recipient } from './messages';

  let { onsent }: { onsent?: (message: SentMessageFieldsFragment, accountIds: string[]) => void } = $props();

  let dialog = $state<Dialog>();
  let form = $state<HTMLElement>();
  let to = $state<Recipient[]>([]);
  let types = $state<AnnouncementType[]>(['INBOX']);
  let tone = $state<StaffMessageTone>('INFO');
  let title = $state('');
  let text = $state('');
  let named = $state(false);
  let tried = $state(false);
  let full = $state(false);
  let sending = $state(false);
  let problem = $state('');
  /** Whom the dialog opened with, so only a change is worth asking about before closing. */
  let given = $state('');

  const mine = $derived(session.me?.identities.find((i) => i.platform === session.me?.displayPlatform) ?? session.me?.identities[0]);
  const from = $derived(named ? clean(mine?.displayName) || 'your name' : 'cyex.tv');
  const ids = () => to.map((r) => r.id).join();
  const dirty = $derived(!!title || !!text || to.map((r) => r.id).join() !== given);

  export function open(recipients: Recipient[] = []) {
    // One on its way keeps its draft: it may still be refused.
    if (sending) return dialog?.open();
    to = addRecipients([], recipients).list;
    given = ids();
    types = ['INBOX'];
    tone = 'INFO';
    title = '';
    text = '';
    named = false;
    tried = false;
    full = false;
    problem = '';
    dialog?.open();
  }

  const errors = $derived({
    to: full ? `You can send to ${RECIPIENTS_MAX} accounts at most.` : tried && !to.length ? 'Add at least one account.' : '',
    types: tried && !types.length ? 'Choose at least one place.' : '',
    title: length(title) > TITLE_MAX || (tried && !length(title)) ? `Enter 1 to ${TITLE_MAX} characters.` : '',
    text: length(text) > TEXT_MAX || (tried && !length(text)) ? `Enter 1 to ${count(TEXT_MAX)} characters.` : '',
  });
  const valid = $derived(
    to.length > 0 && types.length > 0 && length(title) > 0 && length(title) <= TITLE_MAX && length(text) > 0 && length(text) <= TEXT_MAX,
  );

  async function add(id: string, person: Person | null) {
    if (!id) return;
    const r = addRecipients(to, [{ id, name: person?.account.displayName ?? null, avatar: person?.account.avatar ?? null }]);
    to = r.list;
    full = r.refused > 0;
    // A pasted ID brings no name.
    if (!person) lookUp([id]);
    // The field stays ready for the next one.
    await tick();
    form?.querySelector<HTMLInputElement>('input[role="combobox"]')?.focus();
  }

  function remove(id: string) {
    to = to.filter((r) => r.id !== id);
    full = false;
  }

  function toggle(t: AnnouncementType) {
    types = types.includes(t) ? types.filter((x) => x !== t) : PLACES.map((p) => p.value).filter((x) => x === t || types.includes(x));
  }

  /** The Send button: what is wrong first, the question once nothing is. */
  async function attempt(ask: () => void) {
    tried = true;
    if (valid) return ask();
    await tick();
    form?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
  }

  async function send() {
    if (sending || !valid) return;
    sending = true;
    problem = '';
    const accountIds = to.map((r) => r.id);
    try {
      const input = { accountIds, types, tone, title: title.trim(), text: text.trim(), showSender: named };
      const sent = (await gql(SEND_STAFF_MESSAGE, { input })).sendStaffMessage;
      notify(`Message sent to ${count(sent.recipientCount)} ${sent.recipientCount === 1 ? 'account' : 'accounts'}.`);
      sending = false;
      dialog?.close();
      onsent?.(sent, accountIds);
    } catch (e) {
      problem = e instanceof ApiError ? e.message : 'Something went wrong. Nothing was sent.';
    } finally {
      sending = false;
    }
  }

  const nameOf = (r: Recipient) => r.name ?? who(r.id)?.name ?? `…${r.id.slice(-6)}`;
</script>

<Dialog bind:this={dialog} title="New message" class="msg-dlg" busy={sending} guard={dirty}>
  <div class="form" bind:this={form} inert={sending}>
    <div class="fields">
    <div class="f">
      <div class="head"><span class="adm-label">To</span><span class="n" aria-live="polite">{count(to.length)} of {RECIPIENTS_MAX}</span></div>
      <UserFilter label="Add an account" hideLabel placeholder="Name, login, or account ID…" width="100%" value=""
        search={searchStaffPeople} ids={pastedAccount} onchange={add} />
      <ul class="chips" aria-label="Recipients" data-lenis-prevent>
        {#each to as r (r.id)}
          <li class="chip">
            <Avatar src={r.avatar ?? who(r.id)?.avatar} name={nameOf(r)} size={20} tone="tool" />
            <bdi>{clean(nameOf(r))}</bdi>
            <button type="button" aria-label="Remove {iso(nameOf(r))}" onclick={() => remove(r.id)}><Icon name="x" size={14} /></button>
          </li>
        {:else}
          <li class="none">No one added yet.</li>
        {/each}
      </ul>
      <p class="err" role="alert">{errors.to}</p>
    </div>

    <fieldset class="f">
      <legend class="adm-label">Where it shows</legend>
      <div class="checks">
        {#each PLACES as p (p.value)}
          <label class="ui-check"><input type="checkbox" checked={types.includes(p.value)} aria-invalid={errors.types ? 'true' : undefined} onchange={() => toggle(p.value)} />{p.label}</label>
        {/each}
      </div>
      <p class="err" role="alert">{errors.types}</p>
    </fieldset>

    <div class="f">
      <span class="adm-label">Tone</span>
      <Segmented label="Tone" size="s" value={tone} onchange={(v) => (tone = v)} options={[{ value: 'INFO', label: TONE.INFO }, { value: 'WARNING', label: TONE.WARNING }]} />
    </div>

    <label class="f">
      <span class="head"><span class="adm-label">Title</span><span class="n">{count(length(title))} of {TITLE_MAX}</span></span>
      <input class="ui-input" dir="auto" bind:value={title} aria-invalid={errors.title ? 'true' : undefined} />
      <span class="err" role="alert">{errors.title}</span>
    </label>

    <label class="f">
      <span class="head"><span class="adm-label">Message</span><span class="n">{count(length(text))} of {count(TEXT_MAX)}</span></span>
      <textarea class="ui-input" dir="auto" rows="6" bind:value={text} aria-invalid={errors.text ? 'true' : undefined}></textarea>
      <span class="err" role="alert">{errors.text}</span>
    </label>

    <div class="f">
      <span class="adm-label">From</span>
      <Segmented label="From" size="s" value={named ? 'me' : 'site'} onchange={(v) => (named = v === 'me')} options={[{ value: 'site', label: 'cyex.tv' }, { value: 'me', label: 'Your name' }]} />
      <span class="ui-hint">Staff with “View sent messages” can always see who wrote it.</span>
    </div>
    </div>

    <div class="f seen">
      <span class="adm-label">Preview</span>
      {#if types.length}
        <MessagePreview {tone} {types} {title} {text} {from} />
      {:else}
        <span class="ui-hint">Choose a place to see it.</span>
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <p class="problem" role="alert">{problem}</p>
    <button class="ui-btn secondary" type="button" disabled={sending} onclick={() => dialog?.close()}>Cancel</button>
    <Confirm tone="plain" wide label="Send" confirm="Click again: {count(to.length)} {to.length === 1 ? 'account gets' : 'accounts get'} it" busy={sending} onconfirm={send}>
      {#snippet trigger(props)}
        <button class="ui-btn primary send" type="button" {...props} disabled={sending} onclick={() => attempt(props.onclick as () => void)}>
          <span class:off={sending} aria-hidden={sending}>Send</span><span class:off={!sending} aria-hidden={!sending}>Sending…</span>
        </button>
      {/snippet}
    </Confirm>
  {/snippet}
</Dialog>

<style>
  /* What you write on the left and how it will look beside it, always in view; stacked where there is no room. */
  :global(.ui-dialog.msg-dlg) { width: min(980px, calc(100vw - 24px)); }
  .form { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; }
  .fields { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; align-content: start; }
  @media (min-width: 900px) {
    .form { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 24px; }
    .seen { position: sticky; top: 0; align-self: start; }
  }
  .f { display: grid; grid-template-columns: minmax(0, 1fr); justify-items: start; gap: 4px; min-width: 0; margin: 0; padding: 0; border: 0; }
  .f > .ui-input, .f > :global(.uf), .head, .chips, .f > :global(.pre) { justify-self: stretch; }
  legend { padding: 0; margin-bottom: 4px; }
  .head { display: flex; justify-content: space-between; gap: 8px; }
  .n { font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); font-variant-numeric: tabular-nums; }
  textarea.ui-input { resize: vertical; min-height: 120px; }
  /* Room for two rows from the start, so adding people moves nothing under it. */
  .chips { list-style: none; margin: 0; padding: 4px; display: flex; flex-wrap: wrap; align-content: flex-start; gap: 4px; height: 78px; overflow-y: auto; overscroll-behavior: contain;
    border: 1px solid var(--border); border-radius: var(--radius); }
  .chip { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; height: 32px; padding-left: 6px; border: 1px solid var(--border-strong); border-radius: var(--radius-btn);
    background: var(--surface); font-size: var(--t-small); font-weight: 600; }
  .chip bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip button { position: relative; flex: none; display: inline-grid; place-items: center; width: 24px; height: 24px; margin-right: 3px; padding: 0; border: 0; background: none; color: var(--muted); cursor: pointer; }
  .chip button::after { content: ''; position: absolute; inset: -5px -4px; }
  .chip button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { .chip button:hover { color: var(--text); } }
  .none { padding: 4px; font-size: var(--t-small); color: var(--dim); }
  .checks { display: flex; flex-wrap: wrap; gap: 0 16px; }
  /* A line kept for the error, so showing one moves nothing. */
  .err { min-height: 18px; margin: 0; font-size: var(--t-fine); line-height: 18px; color: var(--red); }
  .problem { flex: 1 1 100%; min-height: 36px; margin: 0; font-size: var(--t-fine); line-height: 18px; color: var(--red); overflow-wrap: anywhere; }
  @media (min-width: 900px) { .problem { min-height: 18px; } }
  .send { display: inline-grid; place-items: center; }
  .send span { grid-area: 1 / 1; }
  .off { visibility: hidden; }
</style>
