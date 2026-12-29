<script lang="ts">
  // "Name clashes" for a channel's set (owners and editors): which names the same channel also
  // uses on 7TV, BTTV or FFZ (their channel sets and global sets), so two emotes don't answer to
  // one word in chat. On demand only: nothing is asked until "Check names" is pressed.
  import { ApiError, gql } from '$lib/api';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { clean } from '$lib/format';
  import { SET_NAME_CLASHES } from '$lib/queries';
  import type { SetNameClashesQuery } from '$lib/gql/graphql';
  import { alsoOn, providerLabel } from './clashes';

  let { setId }: { setId: string } = $props();

  type Report = SetNameClashesQuery['setNameClashes'];
  let answer = $state<{ id: string; report: Report } | null>(null);
  let busy = $state(false);
  let error = $state('');
  const report = $derived(answer && answer.id === setId ? answer.report : null);

  async function check() {
    if (busy) return;
    busy = true;
    error = '';
    const id = setId;
    try {
      answer = { id, report: (await gql(SET_NAME_CLASHES, { id })).setNameClashes };
    } catch (e) {
      error = e instanceof ApiError ? e.message : 'Couldn’t check the names. Try again.';
    } finally {
      busy = false;
    }
  }
  const down = $derived((report?.unavailable ?? []).map(providerLabel).join(', '));
</script>

<div class="nc">
  <button class="ui-btn secondary" type="button" disabled={busy} onclick={check}>{busy ? 'Checking…' : report ? 'Check again' : 'Check names'}</button>
  {#if error}<p class="pb-hint err" role="alert">{error}</p>{/if}
  {#if report}
    <div aria-live="polite">
      {#if report.clashes.length}
        <ul class="rows" aria-label="Names used elsewhere too">
          {#each report.clashes as c (c.name)}
            <li>
              <span class="tile"><EmotePicture emote={c.emote.emote} shown={56} alt="" /></span>
              <span class="txt"><bdi class="nm">{clean(c.name)}</bdi><span class="also">{alsoOn(c.sources)}</span></span>
            </li>
          {/each}
        </ul>
      {:else if !report.channel}
        <p class="pb-hint">{report.note}</p>
      {:else}
        <p class="pb-hint">No clashes.</p>
      {/if}
      {#if down}<p class="pb-hint">Couldn’t read {down} just now, so those names weren’t compared. Try again later.</p>{/if}
      {#if report.channel && report.note}<p class="pb-hint">{report.note}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .nc { display: grid; gap: 10px; }
  .nc :global(.ui-btn) { justify-self: start; }
  .err { color: var(--danger); }
  .rows { list-style: none; margin: 0; padding: 0; display: grid; }
  .rows li { display: flex; align-items: center; gap: 10px; min-height: 44px; min-width: 0; padding: 6px 0; }
  .rows li + li { border-top: 1px solid var(--border); }
  .tile { flex: none; width: 64px; height: 36px; display: grid; place-items: center; padding: 4px; border-radius: 3px; background: var(--surface); }
  /* The whole emote, however wide it is. */
  .tile :global(img) { display: block; width: 100%; height: 28px; min-width: 0; object-fit: contain; }
  .txt { display: grid; min-width: 0; }
  .nm { font-size: var(--t-small); font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .also { font-size: var(--t-small); color: var(--muted); }
</style>
