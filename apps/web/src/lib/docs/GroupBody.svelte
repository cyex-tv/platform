<script lang="ts">
  // The sections of one GraphQL group, drawn on the client in place of its sized stubs
  // (lazy-groups.ts fetches the JSON first). Without a payload: the fetch failed, with a retry.
  import State from '$lib/components/State.svelte';
  import GqlOpView from './GqlOpView.svelte';
  import GqlTypeView from './GqlTypeView.svelte';
  import RestOpView from './RestOpView.svelte';
  import type { GroupPayload, NavEntry } from './lazy';

  let {
    payload,
    known,
    base,
    sizes = {},
    onretry,
  }: { payload: GroupPayload | null; known: string[]; base: string; sizes?: Record<string, NavEntry['h']>; onretry?: () => void } = $props();
</script>

{#if payload}
  {#if payload.kind === 'rest'}
    {#each payload.ops as op (op.id)}<RestOpView {op} {base} />{/each}
  {:else if payload.kind === 'ops'}
    {#each payload.ops as op (op.id)}<GqlOpView {op} {known} h={sizes[op.id]} />{/each}
  {:else}
    {#each payload.types as t (t.id)}<GqlTypeView {t} {known} h={sizes[t.id]} />{/each}
  {/if}
{:else}
  <State kind="error" title="Couldn’t load this section." bare>
    {#snippet children()}Check your connection and try again.{/snippet}
    {#snippet actions()}<button type="button" class="ui-btn" onclick={onretry}>Try again</button>{/snippet}
  </State>
{/if}
