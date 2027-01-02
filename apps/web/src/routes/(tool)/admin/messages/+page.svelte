<script lang="ts">
  // Admin: messages to users (ADR 0123). Write one to chosen accounts (users.message) and see what
  // was sent, to whom and who has seen it (users.messages_view). The page opens with either, and
  // shows only that part; Withdraw is in the list (users.messages_withdraw).
  import ComposeMessage from '$lib/admin/messages/ComposeMessage.svelte';
  import SentMessages from '$lib/admin/messages/SentMessages.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import Gate from '$lib/shop/Gate.svelte';
  import { can } from '$lib/tool/session.svelte';

  let compose = $state<ComposeMessage>();
  let sent = $state<SentMessages>();
</script>

<svelte:head><title>Messages - Admin - cyex.tv</title></svelte:head>

<Gate permission="users.messages_view" any={['users.message']}>
  <Bar title="Messages">
    {#snippet actions()}
      {#if can('users.message')}
        <button class="ui-btn primary small" type="button" onclick={() => compose?.open()}><Icon name="plus" size={15} />New message</button>
      {/if}
    {/snippet}
  </Bar>

  {#if can('users.messages_view')}
    <SentMessages bind:this={sent} />
  {:else}
    <State bare title="Write a message.">The list of sent messages needs the View sent messages permission.</State>
  {/if}

  {#if can('users.message')}<ComposeMessage bind:this={compose} onsent={(m) => sent?.add(m)} />{/if}
</Gate>
