<script lang="ts">
  // Plays an offline screen large, for staff: `play.open(screen, name)`. A flashing one waits for its play
  // button here too (OfflinePlayer).
  import Dialog from '$lib/components/Dialog.svelte';
  import type { OfflineScreenFieldsFragment } from '$lib/gql/graphql';
  import OfflinePlayer from '$lib/offline-screens/OfflinePlayer.svelte';

  let dialog: Dialog;
  let screen = $state.raw<OfflineScreenFieldsFragment | null>(null);
  let name = $state('');
  export function open(s: OfflineScreenFieldsFragment, of: string) {
    screen = s;
    name = of;
    dialog.open();
  }
</script>

<Dialog bind:this={dialog} class="os-play" onclose={() => (screen = null)}>
  {#snippet heading()}{#if name}Offline screen of <bdi>{name}</bdi>{:else}Offline screen{/if}{/snippet}
  <div class="stage" data-theme="dark">{#if screen}<OfflinePlayer {screen} label={name ? `Offline screen of ${name}` : 'Offline screen'} />{/if}</div>
  {#snippet footer()}<button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Close</button>{/snippet}
</Dialog>

<style>
  :global(dialog.os-play) { width: min(1120px, calc(100vw - 24px), calc((100dvh - 200px) * 16 / 9)); min-width: min(320px, calc(100vw - 24px)); max-width: none; }
  .stage { position: relative; aspect-ratio: 16 / 9; overflow: hidden; border-radius: var(--radius); background: var(--bg); color: var(--text); }
</style>
