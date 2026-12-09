<script lang="ts">
  // What a moderator weighs beside the pictures: the season, the original and its family's size,
  // who uploaded the version and how old that account is, who made the link and how, whether the
  // version itself is listed, and that the link is locked to the version's picture.
  import Icon from '$lib/components/Icon.svelte';
  import { clean, dateTime } from '$lib/format';
  import { ageText, type Link } from './links';

  type Props = { link: Link; familySize: number | null; ownerSince: string | null };
  let { link: l, familySize, ownerSince }: Props = $props();
  const age = $derived(ownerSince ? ageText(ownerSince) : null);
  const owner = $derived(l.version?.owner ?? null);
</script>

<dl class="adm-facts facts">
  <div><dt>Season</dt><dd>{clean(l.season.name)}{#if l.season.retired}<span class="dim">{' · '}retired</span>{/if}</dd></div>
  <div><dt>Original</dt><dd><bdi>{clean(l.original?.name ?? 'Deleted emote')}</bdi>{#if familySize !== null}<span class="dim">{' · '}{familySize} in family</span>{/if}</dd></div>
  <div>
    <dt>Uploader</dt>
    <dd>{#if owner}<a href="/admin/users/{encodeURIComponent(owner.id)}"><bdi>{clean(owner.displayName)}</bdi></a>{:else}Unknown{/if}</dd>
  </div>
  <div><dt>Account age</dt><dd class:bad={age?.isNew}>{#if age}{age.text}{age.isNew ? ' · new' : ''}{:else}<span class="dim">–</span>{/if}</dd></div>
  <div>
    <dt>Link made by</dt>
    <dd>{#if l.creator}<a href="/admin/users/{encodeURIComponent(l.creator.id)}"><bdi>{clean(l.creator.displayName)}</bdi></a>{:else}Unknown{/if}<span class="dim">{' · '}{l.source === 'UPLOAD' ? 'with the upload' : 'suggested'}</span></dd>
  </div>
  <div><dt>Version emote</dt><dd class:ok={l.versionListed} class:bad={!l.versionListed}>{l.versionListed ? 'Listed' : 'Not listed yet'}</dd></div>
  <div><dt>Locked to</dt><dd class:bad={l.fileChanged}><Icon name="lock" size={12} /> {l.fileChanged ? 'Picture changed' : 'This picture'}</dd></div>
  <div><dt>In queue since</dt><dd class="mono">{dateTime(l.queuedAt)}</dd></div>
</dl>

<style>
  .facts { grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); }
  .dim { font-weight: 400; color: var(--muted); }
  dd a { color: inherit; text-decoration: none; }
  @media (hover: hover) { dd a:hover { text-decoration: underline; text-underline-offset: 2px; } }
  dd :global(svg) { vertical-align: -1px; }
  .ok { color: var(--green); }
  .bad { color: var(--red); }
</style>
