<script lang="ts">
  // What a subscription gives, as four feature boxes: each with its piece of the 3D artwork, a
  // title, one line, and a link to where the benefit is used.
  import Icon from '$lib/components/Icon.svelte';
  import { sectionHref } from '$lib/profile/rows';
  import { BENEFITS, type Benefit } from './hub';
  import SubArt from './SubArt.svelte';

  /** Your account's id (for the links to your cosmetics); null signed out. */
  let { meId = null }: { meId?: string | null } = $props();

  const cosmetics = $derived(meId ? sectionHref(meId, 'cosmetics') : '/me/cosmetics');
  const href = (b: Benefit) => (b.key === 'emotes' ? '/me/sets' : b.key === 'picture' ? '/me/settings/picture' : cosmetics);
  const go = (b: Benefit) => (b.key === 'emotes' ? 'Your sets' : b.key === 'picture' ? 'Profile picture' : 'Your cosmetics');
</script>

<section class="benefits" aria-labelledby="benefits-h">
  <h2 class="label" id="benefits-h">What you get</h2>
  <ul>
    {#each BENEFITS as b (b.key)}
      <li>
        <a class="box" href={href(b)}>
          <span class="stage"><SubArt kind={b.key} icon={b.icon} iconSize={36} /></span>
          <span class="text">
            <span class="t">{b.title}</span>
            <span class="d">{b.text}</span>
            <span class="go">{go(b)}<Icon name="chevron-right" size={14} /></span>
          </span>
        </a>
      </li>
    {/each}
  </ul>
</section>

<style>
  .benefits { margin-top: 32px; }
  .label { margin: 0 0 12px; font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 16px; }
  li { display: grid; min-width: 0; }
  .box { display: grid; grid-template-rows: auto 1fr; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface);
    color: var(--text); text-decoration: none; overflow: hidden; transition: border-color var(--fast); }
  .stage { display: block; height: 188px; background: var(--bg); border-bottom: 1px solid var(--border); }
  .text { display: grid; align-content: start; gap: 4px; padding: 14px 16px 14px; }
  .t { font-size: var(--t-ui); font-weight: 600; }
  .d { font-size: var(--t-small); line-height: 1.5; color: var(--muted); }
  .go { display: inline-flex; align-items: center; gap: 2px; margin-top: 6px; font-size: var(--t-small); font-weight: 600; color: var(--accent-text); }
  .box:active { opacity: .6; }
  @media (hover: hover) and (pointer: fine) { .box:hover { border-color: var(--border-strong); } }
  @media (max-width: 1099.98px) { ul { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (max-width: 639.98px) {
    ul { grid-template-columns: minmax(0, 1fr); gap: 12px; }
    .box { grid-template-rows: none; grid-template-columns: 112px minmax(0, 1fr); }
    .stage { height: auto; min-height: 112px; border-bottom: 0; border-right: 1px solid var(--border); }
  }
</style>
