<script lang="ts">
  // Test harness: a DateInput named by a <label for>, with its bound value shown beside it.
  import DateInput from '$lib/components/DateInput.svelte';
  type Props = { value?: string; type?: 'date' | 'datetime-local'; min?: string; max?: string; required?: boolean; onchange?: () => void };
  let { value = '', type = 'date', min, max, required = false, onchange }: Props = $props();
  // svelte-ignore state_referenced_locally
  let v = $state(value);
</script>

<label for="when">When</label> <DateInput id="when" {type} {min} {max} {required} class="ui-input" bind:value={v} oninput={onchange} />
<output data-testid="value">{v}</output>
<button type="button">Outside</button>
