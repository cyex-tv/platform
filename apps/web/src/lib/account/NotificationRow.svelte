<script lang="ts">
  // One notification, at menu density: a 16px icon, the sentence (one line, two at most), how long
  // ago in mono ("2h", "3d"; the date and time on hover) and, at the row's end, a dot while it is
  // unread. A link when the notification leads somewhere; the sentence is printed as text, never
  // as HTML. Used by the bell's panel, your profile's Notifications tab and its overview.
  //
  // Nothing moves when a notification is read: read and unread differ in colour only (no weight,
  // no padding), and the end slot (the dot, and "Mark as read" over it) is always reserved.
  // `onread` gives an unread row its own "Mark as read" button: it shows on hover and keyboard
  // focus in the dot's place, is not a tab stop (→ from the row reaches it, ← goes back) and on
  // touch screens the dot itself is the button.
  //
  // `variant="detail"` is the whole notification (full sentence, time and link) for an inspector
  // panel. Nothing here is answered: transfer requests are retired (ADR 0014, amendment 2026/11/22).
  import { tick } from 'svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean, dateTime, isoParts } from '$lib/format';
  import ActivityWhen from '$lib/profile/ActivityWhen.svelte';
  import { describe, shortAgo } from './notifications';
  import { inbox, type Note } from './inbox.svelte';
  import { pictureFor } from './note-pictures';

  type Props = {
    note: Note;
    onpick?: (n: Note) => void;
    onread?: (n: Note) => void | Promise<unknown>;
    variant?: 'row' | 'detail';
    /** The row is the one shown beside the list (the profile tab). */
    picked?: boolean;
    /** false: picking never leaves the page (the profile tab shows the pick in its panel). */
    navigate?: boolean;
    /** The row's place in the tab order (a list with roving focus hands out one 0). */
    tab?: 0 | -1;
  };
  let { note, onpick, onread, variant = 'row', picked = false, navigate = true, tab = 0 }: Props = $props();
  const line = $derived(describe(note.kind, note.payload));
  // What stands in the icon's place once it is looked up: the emote, or the person's avatar.
  const shown = $derived(pictureFor(line.pic, inbox.pictures));
  const parts = $derived(isoParts(line.text));
  const plain = $derived(parts.map((p) => p.text).join(''));
  const href = $derived(navigate ? line.href : null);
  let main = $state<HTMLElement>();
  async function markOne() {
    await onread?.(note);
    await tick();
    main?.focus();
  }
</script>

<!-- A staff message: its title, its text with its line breaks, and who it is from. -->
{#snippet letter(m: NonNullable<typeof line.message>)}
  <b class="subject" dir="auto"><bdi>{m.title}</bdi></b>
  {#if m.text}<span class="said" dir="auto">{m.text}</span>{/if}
  <span class="from">{#if m.from}From <bdi>{clean(m.from)}</bdi>{:else}From cyex.tv{/if}</span>
{/snippet}

{#snippet inner()}
  <span class="ico">
    {#if shown?.kind === 'emote'}<EmotePicture emote={shown.emote} shown={20} class="pic" eager />
    {:else if shown}<Avatar src={shown.avatar} name="" size={20} tone="tool" />
    {:else}<Icon name={line.icon} size={16} />{/if}
  </span>
  {#if line.message}
    <span class="letter">{#if !note.read}<span class="sr-only">Unread: </span>{/if}{#if line.message.tone === 'WARNING'}<span class="sr-only">Warning: </span>{/if}{@render letter(line.message)}</span>
  {:else}
    <span class="txt" title={plain}>{#if !note.read}<span class="sr-only">Unread: </span>{/if}{#each parts as p}{#if p.name}<bdi>{p.text}</bdi>{:else}{p.text}{/if}{/each}</span>
  {/if}
  <time class="when ui-mono" datetime={note.createdAt} title={dateTime(note.createdAt)}>{shortAgo(note.createdAt)}</time>
{/snippet}

{#if variant === 'detail'}
  <div class="detail">
    {#if line.message}
      <div class="full letter whole">{@render letter(line.message)}</div>
    {:else}
      <p class="full" class:unread={!note.read}>{#each parts as p}{#if p.name}<bdi>{p.text}</bdi>{:else}{p.text}{/if}{/each}</p>
    {/if}
    <p class="at ui-mono"><Icon name={line.icon} size={14} /><ActivityWhen at={note.createdAt} /></p>
    {#if line.href}<a class="ui-btn secondary small open" href={line.href}>Open</a>{/if}
  </div>
{:else}
  <div class="nrow" class:unread={!note.read} class:picked data-note-row>
    {#if href}
      <a class="main" {href} tabindex={tab} data-note-main bind:this={main} onclick={() => onpick?.(note)}>{@render inner()}</a>
    {:else}
      <button class="main" type="button" tabindex={tab} data-note-main aria-current={picked ? 'true' : undefined} bind:this={main} onclick={() => onpick?.(note)}>{@render inner()}</button>
    {/if}
    <span class="end">
      <span class="dot" aria-hidden="true"></span>
      {#if onread && !note.read}
        <button class="mark" type="button" tabindex="-1" data-note-mark aria-label="Mark as read" title="Mark as read" onclick={markOne}><Icon name="check" size={14} /></button>
      {/if}
    </span>
  </div>
{/if}

<style>
  /* Every size here is whole pixels (a 20px line, 40px rows, 60px for two lines): a list of fractional rows
     has its text snapped differently once it scrolls. */
  .nrow { position: relative; display: flex; }
  .main { flex: 1; min-width: 0; display: grid; grid-template-columns: 20px minmax(0, 1fr) auto; align-items: center; column-gap: 10px;
    min-height: 40px; padding: 10px 36px 10px var(--menu-row-pad); border: 0; border-radius: var(--radius); background: none; color: var(--muted);
    font: inherit; font-size: var(--t-nav); line-height: 20px; text-align: left; text-decoration: none; cursor: pointer;
    transition: background-color var(--fast); }
  /* A fixed 20px box for the icon, an emote or an avatar: nothing moves when the picture arrives, and the
     row stays as tall as its text. */
  .ico { display: grid; place-items: center; width: 20px; height: 20px; color: var(--dim); overflow: hidden; }
  .ico :global(.pic) { width: 20px; height: 20px; object-fit: contain; }
  /* One line, two at most: the whole sentence is the row's tooltip and on the profile tab. */
  .txt { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
  /* A staff message in a row: the title and the first lines; picking it shows the rest. */
  .letter { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; overflow-wrap: anywhere; }
  .subject { font-weight: 600; }
  .said { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; white-space: pre-line; }
  .from { font-size: 12px; color: var(--dim); }
  .whole { justify-self: stretch; gap: 8px; }
  .whole .said { display: block; }
  .when { font-size: 12px; line-height: 18px; color: var(--dim); white-space: nowrap; user-select: none; -webkit-user-select: none; }
  /* Unread: the full text colour, an accent icon and the dot. Colour only, so reading it moves nothing. */
  .unread .main { color: var(--text); }
  .unread .ico { color: var(--accent-text); }
  .main:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .main:active { opacity: .6; transition: none; }
  .picked .main { background: var(--accent-dim); }
  /* The end slot: always there, 32px, over the row's own right padding. */
  .end { position: absolute; top: 0; right: 4px; bottom: 0; width: var(--ctl-s); display: grid; place-items: center; pointer-events: none; }
  .end > * { grid-area: 1 / 1; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: transparent; transition: opacity var(--fast); }
  .unread .dot { background: var(--accent-text); }
  .mark { display: grid; place-items: center; width: var(--ctl-s); height: var(--ctl-s); padding: 0; border: 0; border-radius: var(--radius); background: none;
    color: var(--muted); cursor: pointer; opacity: 0; pointer-events: auto; transition: opacity var(--fast), color var(--fast), background-color var(--fast); }
  .mark:focus-visible { opacity: 1; outline: 2px solid var(--focus-ring); outline-offset: -2px; color: var(--text); }
  .mark:active { opacity: .6; transition: none; }
  /* Keyboard focus on the row shows the button in the dot's place, like hover. */
  .nrow:has(.main:focus-visible) .mark { opacity: 1; }
  .nrow:has(.mark):has(:focus-visible) .dot { opacity: 0; }
  @media (hover: hover) {
    .main:hover { background: var(--row-hover); }
    .nrow:hover .mark { opacity: 1; }
    .nrow:hover:has(.mark) .dot { opacity: 0; }
    .mark:hover { color: var(--text); background: var(--surface-hover); }
  }
  /* Fingers: 48px rows; the dot stays and is the button (44px wide, the row's height). */
  :global(html[data-input='touch']) .main { min-height: 48px; padding-right: 44px; }
  :global(html[data-input='touch']) .ico, :global(html[data-input='touch']) .when { height: 20px; line-height: 20px; }
  :global(html[data-input='touch']) .end { right: 0; width: 44px; }
  :global(html[data-input='touch']) .mark { width: 44px; height: 100%; min-height: 44px; }
  :global(html[data-input='touch']) .mark :global(svg) { display: none; }
  :global(html[data-input='touch']) .nrow:has(.main:focus-visible) .mark { opacity: 0; }
  :global(html[data-input='touch']) .nrow:has(.main:focus-visible):has(.mark) .dot { opacity: 1; }
  @media (forced-colors: active) { .unread .dot { background: Highlight; } }

  .detail { display: grid; justify-items: start; gap: 10px; }
  .full { margin: 0; font-size: var(--t-ui); line-height: 1.5; overflow-wrap: anywhere; }
  .full.unread { font-weight: 600; }
  .at { display: inline-flex; align-items: center; gap: 6px; margin: 0; font-size: 12px; color: var(--muted); }
</style>
