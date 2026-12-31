<script lang="ts">
  // The activity rows of the profile's Activity section: an icon, a sentence with the emote's
  // picture and the names (paints drawn in the paint, name fonts in the font, sets and people as links), and when
  // (ActivityWhen). Every line ends with who did it ("by …"), the account itself included. A paint,
  // badge or font in a line opens its preview (CosmeticPreview). The emote page has its own, shorter rows
  // (EmoteActivityRows); the icons and the "by" rule are shared (activity-view.ts).
  import Icon from '$lib/components/Icon.svelte';
  import { badgeName, shortBadgeName } from '$lib/cosmetics/site-name.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import CosmeticPreview from '$lib/cosmetics/CosmeticPreview.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { fontFits } from '$lib/cosmetics/name-font.svelte';
  import { looks, wantLooks, type Catalog } from '$lib/cosmetics/store.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { ready } from '$lib/emote';
  import { clean } from '$lib/format';
  import ActivityWhen from './ActivityWhen.svelte';
  import type { ActivityItem } from './activity';
  import { ICON, namesActor } from './activity-view';

  /** `pictures: false` drops the emote's picture from each row (the emote's own page already shows it). */
  type Props = { items: ActivityItem[]; catalog?: Catalog | null; pictures?: boolean };
  let { items, catalog = null, pictures = true }: Props = $props();

  // Who did each change, in their paint and badge: the shared cosmetics cache, one batch per list.
  $effect(() => wantLooks(items.flatMap((i) => [i.actor?.id, i.editor?.id])));
</script>

{#snippet emote(i: ActivityItem)}
  {#if i.emote}
    <a class="emote-link" href="/emotes/{encodeURIComponent(i.emote.id)}"><strong><bdi>{clean(i.emote.name)}</bdi></strong>{#if pictures && ready(i.emote.picture)} <EmotePicture emote={i.emote.picture} class="pic" />{/if}</a>
  {/if}
{/snippet}
{#snippet setName(i: ActivityItem)}
  {#if i.set}<a href="/sets/{i.set.id}"><strong><bdi>{clean(i.set.name)}</bdi></strong></a>
  {:else}<strong><bdi>{clean(i.to ?? 'a set')}</bdi></strong>{/if}
{/snippet}
{#snippet paint(i: ActivityItem, id: string | null | undefined, name: string | null | undefined)}
  {@const p = id ? catalog?.paints.get(id) : null}
  {#if p}
    <CosmeticPreview kind="paint" paint={p} name={clean(i.actor?.displayName ?? p.name)}>
      {#snippet trigger(props)}<button class="cos" type="button" {...props} aria-label="Preview paint: {clean(p.name)}"><strong><PaintedName name={p.name} paint={p} /></strong></button>{/snippet}
    </CosmeticPreview>
  {:else if name}<strong><bdi>{clean(name)}</bdi></strong>{:else}<strong>none</strong>{/if}
{/snippet}
{#snippet badge(i: ActivityItem, id: string | null | undefined, name: string | null | undefined)}
  {@const b = id ? catalog?.badges.get(id) : null}
  {#if b}
    <CosmeticPreview kind="badge" badge={b} name={clean(i.actor?.displayName ?? badgeName(b))}>
      {#snippet trigger(props)}<button class="cos bdg" type="button" {...props} aria-label="Preview badge: {clean(badgeName(b))}"><BadgeIcon badge={b} size={18} /><strong><bdi>{clean(badgeName(b))}</bdi></strong></button>{/snippet}
    </CosmeticPreview>
  {:else if name}<strong><bdi>{clean(shortBadgeName(name))}</bdi></strong>{:else}<strong>none</strong>{/if}
{/snippet}
{#snippet font(i: ActivityItem, id: string | null | undefined, name: string | null | undefined)}
  {@const f = id ? catalog?.fonts.find((x) => x.id === id) : null}
  {#if f}
    {@const who = clean(i.actor?.displayName ?? '')}
    <CosmeticPreview kind="font" font={f} paint={i.actor ? looks[i.actor.id]?.paint : null} accountId={i.actor?.id} name={fontFits(who) ? who : f.name}>
      {#snippet trigger(props)}<button class="cos" type="button" {...props} aria-label="Preview name font: {clean(f.name)}"><strong><PaintedName name={f.name} font={f.id} /></strong></button>{/snippet}
    </CosmeticPreview>
  {:else if name}<strong><bdi>{clean(name)}</bdi></strong>{:else}<strong>none</strong>{/if}
{/snippet}
{#snippet person(p: { id: string; displayName: string })}
  <a class="who" href="/users/{encodeURIComponent(p.id)}"><PaintedName name={p.displayName} paint={null} font={null} badge={null} color={looks[p.id]?.nameColor} /></a>
{/snippet}
{#snippet cosmetic(i: ActivityItem, kind: 'paint' | 'badge' | 'font', end: 'from' | 'to')}
  {@const id = end === 'from' ? i[kind]?.fromId : i[kind]?.toId}
  {@const name = end === 'from' ? i[kind]?.fromName : i[kind]?.toName}
  {#if kind === 'paint'}{@render paint(i, id, name)}{:else if kind === 'badge'}{@render badge(i, id, name)}{:else}{@render font(i, id, name)}{/if}
{/snippet}
{#snippet cosmetics(i: ActivityItem)}
  {@const kinds = (['paint', 'badge', 'font'] as const).filter((k) => i[k] && i[k].fromId !== i[k].toId)}
  {#each kinds as k, n (k)}{#if n === 0}Changed {k} from {@render cosmetic(i, k, 'from')} to {@render cosmetic(i, k, 'to')}{:else}, {n === kinds.length - 1 ? 'and ' : ''}{k} to {@render cosmetic(i, k, 'to')}{/if}{:else}Changed cosmetics{/each}
{/snippet}

<ol class="feed">
  {#each items as i (i.id)}
    <li class="item">
      <span class="ic" aria-hidden="true"><Icon name={ICON[i.kind]} size={18} /></span>
      <span class="body">
        <span class="line">
          {#if i.kind === 'added'}Added {@render emote(i)} to {@render setName(i)}
          {:else if i.kind === 'removed'}Removed {@render emote(i)} from {@render setName(i)}
          {:else if i.kind === 'renamed'}Renamed <strong><bdi>{clean(i.from)}</bdi></strong> to {@render emote(i)} in {@render setName(i)}
          {:else if i.kind === 'active'}Made {@render setName(i)} the active set{#if i.from}{' instead of '}<strong><bdi>{clean(i.from)}</bdi></strong>{/if}
          {:else if i.kind === 'cosmetics'}{@render cosmetics(i)}
          {:else if i.kind === 'uploaded'}Published {@render emote(i)}
          {:else if i.kind === 'created'}Made the set {@render setName(i)}
          {:else if i.kind === 'editorAdded'}{#if i.editor}Added {@render person(i.editor)} as an editor{:else}Added an editor{/if}
          {:else if i.kind === 'editorRemoved'}{#if i.editor && i.actor?.id === i.editor.id}{@render person(i.editor)} stopped being an editor{:else if i.editor}Removed {@render person(i.editor)} as an editor{:else}Removed an editor{/if}
          {:else}Renamed the set <strong><bdi>{clean(i.from)}</bdi></strong> to <strong><bdi>{clean(i.to ?? i.set?.name)}</bdi></strong>{/if}
          {#if i.actor && namesActor(i)} by {@render person(i.actor)}{/if}
        </span>
        <span class="when"><ActivityWhen at={i.at} /></span>
      </span>
    </li>
  {/each}
</ol>

<style>
  .feed { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--border); }
  .item { display: flex; gap: 14px; padding: 14px 4px; border-bottom: 1px solid var(--border); }
  .ic { flex: none; display: grid; place-items: center; width: 24px; height: 28px; color: var(--muted); }
  .body { display: grid; gap: 2px; min-width: 0; }
  .line { font-size: var(--t-ui); line-height: 28px; overflow-wrap: anywhere; color: var(--muted); }
  /* Only the line's own parts: a cosmetic's preview pop-up sits inside the line too, and keeps its own look. */
  .line > strong, .line > a strong, .cos strong { font-weight: 600; color: var(--text); }
  .line > a { color: var(--text); font-weight: 500; text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .emote-link :global(.pic) { display: inline-block; height: 28px; width: auto; max-width: 64px; margin: 0 2px; vertical-align: middle; }
  /* A paint or badge in a sentence: plain text that opens its preview. */
  .cos { display: inline; padding: 0; border: 0; background: none; font: inherit; color: inherit; cursor: pointer;
    text-decoration: underline dotted var(--border-strong); text-underline-offset: 3px; }
  /* A badge: its picture before its name, like a badge before a person's name. */
  .bdg { display: inline-flex; align-items: center; gap: .35em; max-width: 100%; vertical-align: bottom; text-decoration: none; }
  .bdg strong { min-width: 0; text-decoration: underline dotted var(--border-strong); text-underline-offset: 3px; }
  .cos:active { opacity: .6; transition: none; }
  @media (hover: hover) { .cos:hover, .bdg:hover strong { text-decoration-color: currentColor; } }
  /* A person is named like everywhere else on the site (role colour or paint), without the link underline. */
  .line > a.who { text-decoration: none; font-weight: inherit; }
  /* Only a name in it, so it stands on the sentence's line, also beside an emote's picture. */
  .who :global(.pn) { vertical-align: baseline; }
  .when { font-size: var(--t-fine); color: var(--muted); }
  @media (hover: hover) { .line > a:hover { text-decoration-color: currentColor; } }
</style>