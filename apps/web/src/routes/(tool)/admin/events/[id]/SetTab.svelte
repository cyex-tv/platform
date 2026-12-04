<script lang="ts">
  // The event set: its emotes, and the way to change them. Staff edit it in the normal set editor
  // (/me/sets/<id>); only emotes approved for personal use can be added. People who hold the set
  // see changes in their chat at once, so the editor warns first.
  import Icon from '$lib/components/Icon.svelte';
  import { clean, count } from '$lib/format';
  import type { AdminEventFieldsFragment } from '$lib/gql/graphql';
  import { canAny } from '$lib/tool/can-any';

  let { event }: { event: AdminEventFieldsFragment } = $props();
  const canManage = canAny('events.manage', 'events.edit');
</script>

<section class="adm-flat" aria-labelledby="ev-s">
  <h2 class="adm-label" id="ev-s">Event set <span class="n">{count(event.set.emotes.length)} of {count(event.set.capacity)}</span></h2>
  {#if event.holderCount > 0}
    <p class="warn" role="status"><Icon name="flag" size={14} />{count(event.holderCount)} {event.holderCount === 1 ? 'person holds' : 'people hold'} this set; changes show in their chat and need the <code>events.edit_held</code> permission.</p>
  {/if}
  <p class="ui-hint">Only emotes approved for personal use can be added.</p>
  {#if canManage}
    <p><a class="ui-btn secondary small" href="/me/sets/{encodeURIComponent(event.set.id)}"><Icon name="pencil" size={14} />Edit set<Icon name="arrow-up-right" size={13} /></a></p>
  {/if}
  {#if event.set.emotes.length}
    <ul class="adm-rows emotes" aria-label="Emotes in the set">
      {#each event.set.emotes as m (m.emote.id)}
        <li>
          <a href="/emotes/{encodeURIComponent(m.emote.id)}"><bdi>{clean(m.name)}</bdi></a>
          {#if m.name !== m.emote.name}<span class="dim">{clean(m.emote.name)}</span>{/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="ui-hint">No emotes yet.</p>
  {/if}
</section>

<style>
  .n { margin-left: 8px; font-family: var(--font-mono); color: var(--dim); }
  .warn { display: flex; align-items: center; gap: 6px; margin: 0; font-size: var(--t-small); color: var(--yellow); }
  .ui-hint { margin: 0; }
  .emotes { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 0 16px; padding: 0; list-style: none; }
  .emotes li { display: flex; gap: 8px; align-items: baseline; min-height: 36px; padding: 0; overflow: hidden; }
  .emotes a { color: var(--text); font-weight: 600; text-decoration: none; overflow-wrap: anywhere; }
  .dim { color: var(--dim); font-size: var(--t-fine); }
</style>
