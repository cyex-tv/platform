<script lang="ts">
  // A moment in the reader's own time zone (`2026/12/31 23:59`, 24-hour). The server draws the page
  // in its own zone, so the text is formatted again once the page runs in the browser: what shows
  // after that is always the reader's local time. The full moment is in `datetime` and the title.
  import { onMount } from 'svelte';
  import { date, dateTime } from '$lib/format';

  type Props = { iso: string; withTime?: boolean; class?: string };
  let { iso, withTime = true, class: cls = '' }: Props = $props();

  const format = (v: string) => (withTime ? dateTime(v) : date(v));
  let mounted = $state(false);
  onMount(() => {
    mounted = true;
  });
  const zone = $derived(mounted ? Intl.DateTimeFormat().resolvedOptions().timeZone : '');
</script>

<!-- Drawn again once mounted: hydration keeps the server's text, so the browser's own replaces it. -->
{#key mounted}<time class={cls} datetime={iso} title={zone ? `${dateTime(iso)} (${zone})` : undefined}>{format(iso)}</time>{/key}
