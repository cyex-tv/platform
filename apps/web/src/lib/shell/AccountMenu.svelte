<script lang="ts">
  // The one account menu: the same trigger (your avatar; the name, paint and badge are in the menu's
  // header) and the same popover on every
  // page, public or signed in. A menu: the trigger says expanded or not, the panel is a
  // list of menu items (AccountLinks, shared with the phone menu sheet). Renders nothing signed out;
  // the AppHeader shows Sign in in that slot instead.
  import Avatar from '$lib/components/Avatar.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { clean } from '$lib/format';
  import { session } from '$lib/tool/session.svelte';
  import AccountLinks from './AccountLinks.svelte';
  import { whatsNew } from '$lib/changelog/seen.svelte';

  let { open = $bindable(false) }: { open?: boolean } = $props();

  // After the session ends mid-use the menu stops showing the account (the page keeps it).
  const me = $derived(session.ended ? null : session.me);
  const who = $derived(me?.identities[0]);
  const name = $derived(clean(who?.displayName));
</script>

{#if me}
  <Popover label="Your account" kind="menu" align="end" width="260px" hover bind:open>
    {#snippet trigger(props)}
      <button class="who" type="button" {...props}>
        <span class="pic"><Avatar src={me?.avatar ?? who?.avatar} {name} size={36} fill eager />{#if whatsNew.unseen}<span class="dot" aria-hidden="true"></span>{/if}</span>
        <span class="sr-only">Your account: <bdi>{name}</bdi>{#if whatsNew.unseen}, something new in What’s new{/if}</span>
      </button>
    {/snippet}
    <AccountLinks menu onpick={() => (open = false)} />
  </Popover>
{:else if !session.known}
  <!-- Who you are isn't known yet (the first answer is on its way): the trigger's shape with a
       blank avatar, so the box isn't empty and nothing moves when the answer lands. -->
  <span class="who hold" data-account-hold aria-hidden="true"><span class="ghost"></span></span>
{/if}

<style>
  /* All picture: the button is your avatar at the control's size, no frame around it (owner,
     2026/12/05). Hover and open show as a ring outside it; the header's tools share the width of the
     right-hand panel (300px), which leaves no room for the name. */
  .who { position: relative; display: flex; width: var(--ctl-h); height: var(--ctl-h); padding: 0;
    border: 0; border-radius: var(--radius-btn); background: transparent; color: var(--text);
    font: inherit; cursor: pointer;
    transition: box-shadow var(--fast), transform var(--dur-press) ease-out; }
  .who:active { transform: scale(var(--press)); }
  .who[aria-expanded='true'] { box-shadow: 0 0 0 2px var(--border-strong); }
  /* Something new in the changelog: a small accent dot on the avatar's corner, ringed in the bar's ground. */
  .pic { position: relative; display: flex; width: 100%; height: 100%; }
  .dot { position: absolute; top: -2px; right: -2px; width: 9px; height: 9px; border-radius: 50%; background: var(--accent);
    box-shadow: 0 0 0 2px var(--bg); }
  @media (forced-colors: active) { .dot { background: Highlight; } }
  .hold { cursor: default; pointer-events: none; }
  .ghost { width: 100%; height: 100%; border-radius: var(--radius); background: var(--neutral-chip, var(--surface-2)); }
  @media (hover: hover) { .who:hover { box-shadow: 0 0 0 2px var(--border-strong); } }
    @media (forced-colors: active) { .who[aria-expanded='true'] { outline: 2px solid Highlight; outline-offset: 1px; } }
</style>
