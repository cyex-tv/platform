<script lang="ts">
  // The note under a field with a maxlength once the text reaches it: the browser cuts what is
  // typed or pasted past the limit without a word. Nothing shows before that.
  let { value, max, id }: { value: string; max: number; id?: string } = $props();
</script>

{#if value.length >= max}<span class="ui-hint" {id} role="status">Up to {max} characters.</span>{/if}
