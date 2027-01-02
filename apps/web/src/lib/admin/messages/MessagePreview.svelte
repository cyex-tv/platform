<script lang="ts">
  // A message from staff as it will show in each chosen place, nothing clickable: the looks of the
  // announcement preview, with a light tint over the whole surface for a warning.
  import Icon from '$lib/components/Icon.svelte';
  import type { AnnouncementType, StaffMessageTone } from '$lib/gql/graphql';
  import { TONE } from './messages';

  type Props = { tone: StaffMessageTone; types: readonly AnnouncementType[]; title: string; text: string; from: string };
  let { tone, types, title, text, from }: Props = $props();

  const head = $derived(title.trim() || 'Your title shows here.');
  const body = $derived(text.trim() || 'Your message shows here.');
  const icon = $derived(tone === 'WARNING' ? 'flag' : 'info');
</script>

<div class="pre" class:warn={tone === 'WARNING'}>
  {#if types.includes('BANNER')}
    <p class="cap">Banner</p>
    <div class="bar" role="img" aria-label="Banner preview, {TONE[tone]}">
      <span class="kind"><Icon name={tone === 'WARNING' ? 'flag' : 'message-square'} size={15} />{tone === 'WARNING' ? 'Warning' : 'Message'}</span>
      <p class="line" dir="auto"><strong class:none={!title.trim()}><bdi>{head}</bdi></strong></p>
      <span class="read">Read</span>
      <span class="x"><Icon name="x" size={14} /></span>
    </div>
  {/if}
  {#if types.includes('POPUP')}
    <p class="cap">Pop-up</p>
    <div class="pop" role="img" aria-label="Pop-up preview, {TONE[tone]}">
      <div class="ph">
        <span class="ic"><Icon name={icon} size={18} /></span>
        <strong class:none={!title.trim()} dir="auto">{head}</strong>
      </div>
      <p class="from pad">From <bdi>{from}</bdi></p>
      <p class="body" class:none={!text.trim()} dir="auto">{body}</p>
      <div class="foot"><span class="btn">Got it</span></div>
    </div>
  {/if}
  {#if types.includes('INBOX')}
    <p class="cap">Inbox</p>
    <div class="inbox" role="img" aria-label="Inbox preview, {TONE[tone]}">
      <span class="ic"><Icon name={icon} size={16} /></span>
      <span class="it">
        <strong class:none={!title.trim()} dir="auto">{head}</strong>
        <span class="sub" dir="auto">{body}</span>
        <span class="from">From <bdi>{from}</bdi></span>
      </span>
    </div>
  {/if}
</div>

<style>
  .pre { min-width: 0; --tint: var(--surface); }
  .pre.warn { --tint: color-mix(in srgb, var(--yellow) 9%, var(--surface)); }
  .cap { margin: 10px 0 6px; font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .cap:first-child { margin-top: 0; }
  .none { color: var(--dim); }
  .from { font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; }
  .read { flex: none; color: var(--accent-text); font-size: var(--t-nav); font-weight: 600; }
  .ic { flex: none; display: inline-flex; color: var(--dim); }
  .warn .ic, .warn .kind :global(svg) { color: var(--yellow); }
  .bar { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 10px; border-block: 1px solid var(--border); background: var(--tint); }
  .kind { flex: none; display: inline-flex; align-items: center; gap: 6px; min-height: 24px; color: var(--muted); font-size: var(--t-fine); font-weight: 600; }
  .line { flex: 1; min-width: 0; margin: 0; line-height: 24px; font-size: var(--t-small); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .line strong { font-weight: 600; }
  .x { flex: none; display: grid; place-items: center; width: 24px; height: 24px; color: var(--dim); }
  .pop { border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--tint); overflow: hidden; }
  .ph { display: flex; align-items: flex-start; gap: 10px; padding: 12px 12px 0; }
  .ph strong { flex: 1; min-width: 0; font-size: var(--t-dialog); font-weight: 600; overflow-wrap: anywhere; }
  .pad { margin: 2px 12px 0; }
  .body { margin: 0; padding: 8px 12px 12px; font-size: var(--t-small); line-height: 1.5; color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
  .body.none { color: var(--dim); }
  .foot { display: flex; justify-content: flex-end; padding: 8px 12px; border-top: 1px solid var(--border); }
  .btn { padding: 4px 10px; border: 1px solid var(--primary); border-radius: var(--radius); background: var(--primary); color: var(--primary-ink); font-size: var(--t-small); font-weight: 600; }
  .inbox { display: flex; align-items: flex-start; gap: 10px; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--tint); }
  .inbox .ic { padding-top: 2px; }
  .it { display: grid; min-width: 0; gap: 2px; }
  .it strong { font-size: var(--t-small); font-weight: 600; overflow-wrap: anywhere; }
  .sub { font-size: var(--t-fine); color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
</style>
