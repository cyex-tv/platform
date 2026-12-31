<script lang="ts">
  // An upload's name, uploader (in their paint or role colour), when, flags, tags, where it came
  // from (OriginChips: country, region, script) and its facts: state once decided, both
  // approvals and the id. An animated upload says how many frames it has (the queue only).
  import { clean, dateTime } from '$lib/format';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { useCopied } from '$lib/clipboard.svelte';
  import { STATE_LABEL } from '$lib/tool/state';
  import { APPROVAL_LABEL, kindOf, tooWideForPersonal } from '../queue';
  import type { Only } from './origin';
  import OriginChips from './OriginChips.svelte';
  import { framesText } from './queue-state';

  type Props = { emote: EmoteFieldsFragment & { frameCount?: number | null }; big?: boolean; headingId?: string; only?: Only };
  let { emote: e, big = false, headingId, only }: Props = $props();
  const idCopy = useCopied();
  const frames = $derived(framesText(e));
  const label = (v?: string) => (v ? (APPROVAL_LABEL[v] ?? v) : 'Pending');
</script>

<section class="adm-sec who">
  <span class="adm-label">{kindOf(e)}</span>
  <h2 class="adm-name" class:big id={headingId}><bdi>{clean(e.name)}</bdi></h2>
  <p class="by">
    {#if e.owner}
      <a class="owner" href="/admin/users/{encodeURIComponent(e.owner.id)}"><span class="sr-only">Uploaded by </span><PaintedName accountId={e.owner.id} name={e.owner.displayName} /></a>
    {:else}<span>Unknown uploader</span>{/if}
    <span class="when">uploaded <time class="adm-num" datetime={e.createdAt}>{dateTime(e.createdAt)}</time></span>
  </p>
  <div class="labels">
    {#if frames || e.flags.zeroWidth || e.flags.wide || e.flags.private || tooWideForPersonal(e)}
      <ul class="adm-flags" aria-label="Flags">
        {#if frames}<li>{frames}</li>{/if}
        {#if e.flags.zeroWidth}<li class="on"><Icon name="layers" size={13} />Zero-width</li>{/if}
        {#if e.flags.wide}<li class="on"><Icon name="wide" size={13} />Wide</li>{/if}
        {#if tooWideForPersonal(e)}<li class="warn">Wider than 3:1</li>{/if}
        {#if e.flags.private}<li class="on"><Icon name="lock" size={13} />Private</li>{/if}
      </ul>
    {/if}
    <OriginChips emote={e} {only} />
    {#if e.tags.length}
      <ul class="tags" aria-label="Tags">{#each e.tags as t (t)}<li class="tag"><span class="hash" aria-hidden="true">#</span><bdi>{t}</bdi></li>{/each}</ul>
    {/if}
  </div>
  <dl class="adm-facts" style:grid-template-columns="repeat({e.state === 'PENDING' ? 2 : 3}, minmax(0, 1fr))">
    {#if e.state !== 'PENDING'}<div><dt>State</dt><dd class:ok={e.state === 'APPROVED'} class:bad={e.state === 'REJECTED' || e.state === 'TAKEN_DOWN'}>{STATE_LABEL[e.state]}</dd></div>{/if}
    <div><dt>Public listing</dt><dd class:ok={e.approvals?.publicListing === 'APPROVED'} class:bad={e.approvals?.publicListing === 'DENIED'}>{label(e.approvals?.publicListing)}</dd></div>
    <div><dt>Personal use</dt><dd class:ok={e.approvals?.personalUse === 'APPROVED'} class:bad={e.approvals?.personalUse === 'DENIED'}>{label(e.approvals?.personalUse)}</dd></div>
    <div class="id"><dt>ID</dt><dd class="mono"><span class="idv">{e.id}</span><IconButton label={idCopy.copied ? 'Copied' : 'Copy ID'} icon={idCopy.copied ? 'check' : 'copy'} size="s" onclick={() => idCopy.copy(e.id)} /></dd></div>
  </dl>
</section>

<style>
  p { margin: 0; }
  .big { font-size: 24px; letter-spacing: -.02em; }
  .by { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; font-size: var(--t-small); color: var(--muted); min-width: 0; }
  .owner { font-weight: 700; text-decoration: none; min-width: 0; max-width: 100%; }
  @media (hover: hover) { .owner:hover { text-decoration: underline; text-underline-offset: 2px; } }
  .when { white-space: nowrap; }
  .labels { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; }
  .labels:empty { display: none; }
  .tags { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 6px; }
  .tag { display: inline-flex; align-items: center; height: 24px; padding: 0 8px; border-radius: var(--radius); background: var(--neutral-chip); font-size: var(--t-fine); font-weight: 600; }
  .hash { color: var(--dim); }
  .adm-facts { margin-top: 4px; }
  .adm-facts .id { grid-column: 1 / -1; }
  .adm-facts .id dd { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
  .idv { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  dd.ok { color: var(--green); }
  dd.bad { color: var(--red); }
</style>
