<script lang="ts">
  // The announcement as it will show (the same looks as the real ones, nothing clickable): the
  // bar under the header (kind's icon and word, a small emote or badge, the line and its link),
  // the pop-up window (title, text, button link) and the inbox item, for each chosen type.
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import type { Badge } from '$lib/cosmetics/store.svelte';
  import { ready, type Picture } from '$lib/emote';
  import type { AnnouncementKind, AnnouncementType } from '$lib/gql/graphql';
  import { KIND } from '$lib/shell/announcement';

  type Props = {
    kind: AnnouncementKind;
    text: string;
    /** The link's address when it is a safe one, else null (no link shows). */
    href?: string | null;
    linkLabel?: string;
    /** An emote's picture when it is known; `emoteSet` says one is chosen even when it is not. */
    emote?: Picture | null;
    emoteSet?: boolean;
    badge?: Badge | null;
    types?: AnnouncementType[];
    title?: string;
    details?: string;
  };
  let { kind, text, href = null, linkLabel = '', emote = null, emoteSet = false, badge = null, types = ['BANNER'], title = '', details = '' }: Props = $props();
  const k = $derived(KIND[kind]);
  const line = $derived(text.trim());
  const head = $derived(title.trim() || 'Your title shows here.');
  const body = $derived(details.trim() || line || 'Your text shows here.');
</script>

{#if types.includes('BANNER')}
<p class="cap">Banner</p>
<div class="bar" role="img" aria-label="Banner preview">
  <span class="kind"><Icon name={k.icon} size={15} /><span class="word">{k.label}</span></span>
  {#if emote && ready(emote)}
    <span class="art"><EmotePicture {emote} alt="" class="pic" /></span>
  {:else if emoteSet}
    <span class="art"><span class="ph"></span></span>
  {:else if badge}
    <span class="art"><BadgeIcon {badge} size={18} /></span>
  {/if}
  <p class="text" class:none={!line}>
    <bdi>{line || 'Your line shows here.'}</bdi>
    {#if href}<span class="go">{linkLabel.trim() || 'Learn more'}<Icon name="chevron-right" size={14} /></span>{/if}
  </p>
  <span class="x"><Icon name="x" size={14} /></span>
</div>
{/if}
{#if types.includes('POPUP')}
  <p class="cap">Pop-up</p>
  <div class="pop" role="img" aria-label="Pop-up preview">
    <div class="ph-head">
      {#if emote && ready(emote)}<span class="art"><EmotePicture {emote} alt="" class="pic" /></span>{:else if badge}<span class="art"><BadgeIcon {badge} size={24} /></span>{/if}
      <strong class:none={!title.trim()}><bdi>{head}</bdi></strong>
      <span class="x"><Icon name="x" size={14} /></span>
    </div>
    <p class="pbody" class:none={!details.trim() && !line}><bdi>{body}</bdi></p>
    <div class="pfoot">
      {#if href}<span class="pbtn">{linkLabel.trim() || 'Learn more'}</span>{/if}
      <span class="pbtn main">Got it</span>
    </div>
  </div>
{/if}
{#if types.includes('INBOX')}
  <p class="cap">Inbox</p>
  <div class="inbox" role="img" aria-label="Inbox preview">
    <span class="dot"></span>
    <span class="ic"><Icon name="message-square" size={16} /></span>
    <span class="itext">
      <strong class:none={!title.trim()}><bdi>{head}</bdi></strong>
      <span class="isub"><bdi>{body}</bdi></span>
    </span>
  </div>
{/if}

<style>
  .cap { margin: 10px 0 6px; font-size: var(--t-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .cap:first-child { margin-top: 0; }
  .none { color: var(--dim); }
  .pop { border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--elevated); overflow: hidden; }
  .ph-head { display: flex; align-items: center; gap: 10px; padding: 12px 8px 0 12px; }
  .ph-head strong { flex: 1; min-width: 0; font-size: var(--t-dialog); font-weight: 600; letter-spacing: -.01em; overflow-wrap: anywhere; }
  .pbody { margin: 0; padding: 8px 12px 12px; font-size: var(--t-small); line-height: 1.5; color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
  .pfoot { display: flex; justify-content: flex-end; gap: 8px; padding: 8px 12px; border-top: 1px solid var(--border); }
  .pbtn { padding: 4px 10px; border: 1px solid var(--border-strong); border-radius: var(--radius); font-size: var(--t-small); font-weight: 600; }
  .pbtn.main { background: var(--primary); border-color: var(--primary); color: var(--primary-ink); }
  .inbox { position: relative; display: flex; align-items: flex-start; gap: 10px; padding: 10px 12px 10px 20px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); }
  .dot { position: absolute; left: 8px; top: 16px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent-text); }
  .ic { flex: none; color: var(--dim); padding-top: 2px; }
  .itext { display: grid; min-width: 0; gap: 2px; }
  .itext strong { font-size: var(--t-small); font-weight: 600; overflow-wrap: anywhere; }
  .isub { font-size: var(--t-fine); color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
  /* A flat strip, like the real bar: hairlines above and below, no box. */
  .bar { display: flex; align-items: flex-start; gap: 10px; min-height: 44px; padding: 10px 0; border-block: 1px solid var(--border); background: transparent; }
  .kind { flex: none; display: inline-flex; align-items: center; gap: 6px; min-height: 24px; color: var(--muted); font-size: var(--t-fine); font-weight: 600; }
  .kind :global(svg) { color: var(--dim); }
  .art { flex: none; display: inline-flex; align-items: center; min-height: 24px; }
  .art :global(.pic) { height: 22px; width: auto; max-width: 66px; object-fit: contain; }
  .ph { width: 22px; height: 22px; border: 1px dashed var(--border-strong); border-radius: var(--radius); }
  .text { flex: 1; min-width: 0; margin: 0; font-size: var(--t-nav); font-weight: 500; color: var(--text); line-height: 24px; overflow-wrap: anywhere; }
  .text.none { color: var(--dim); }
  .go { display: inline-flex; align-items: center; gap: 2px; margin-left: 8px; color: var(--accent-text); font-weight: 600; white-space: nowrap; }
  .x { flex: none; display: grid; place-items: center; width: 24px; height: 24px; color: var(--dim); }
</style>
