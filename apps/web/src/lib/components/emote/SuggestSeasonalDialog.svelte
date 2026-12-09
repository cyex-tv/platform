<script lang="ts">
  // "Suggest a seasonal version" (ADR 0063), from an emote's Seasonal tab: this emote is the
  // original; pick the season and the emote on cyex.tv that is its version (EmotePicker). The link
  // goes to review on its own (`suggestSeasonalVersion`); nothing shows until a moderator approves
  // it. A version that is still in review itself says so: the link waits for it ("Emote in
  // review"). Refusals are the API's own words (too new, standing, a copy, already linked...).
  //   <SuggestSeasonalDialog bind:this={dlg} original={e} {seasons} />      dlg.open()
  import { gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import EmotePicker, { type PickedEmote } from '$lib/components/EmotePicker.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { ready } from '$lib/emote';
  import { clean, iso } from '$lib/format';
  import { SUGGEST_SEASONAL_VERSION } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import type { PageEmote } from './emote-page';
  import { inReview, seasonalProblem, type Season } from './seasonal.svelte';

  type Props = { original: PageEmote; seasons: readonly Season[]; onsent?: () => void };
  let { original, seasons, onsent }: Props = $props();

  const uid = $props.id();
  let dialog: Dialog;
  const open_ = $derived(seasons.filter((s) => !s.retired));
  let season = $state('');
  let version = $state<PickedEmote | null>(null);
  let query = $state('');
  let sending = $state(false);
  let problem = $state<string | null>(null);
  let tried = $state(false);
  const pickError = $derived(tried && !version ? 'Pick the emote that is the seasonal version.' : null);

  export function open() {
    season = open_[0]?.key ?? '';
    version = null;
    query = '';
    problem = null;
    tried = false;
    dialog.open();
  }

  const seasonName = $derived(open_.find((s) => s.key === season)?.name ?? 'seasonal');
  const waiting = $derived(!!version && inReview(version));

  async function send(ev: SubmitEvent) {
    ev.preventDefault();
    if (sending) return;
    problem = null;
    tried = true;
    if (!version) return;
    if (!season) return;
    sending = true;
    try {
      await gql(SUGGEST_SEASONAL_VERSION, { input: { season, versionId: version.id, originalId: original.id } });
      const v = iso(version.name);
      notify(
        waiting
          ? `Sent for review. ${v} is still in review itself; the link is reviewed once it’s approved.`
          : `Sent for review. ${v} shows up as the ${seasonName} version of ${iso(original.name)} once a moderator approves the link.`,
      );
      dialog.close();
      onsent?.();
    } catch (e) {
      problem = seasonalProblem(e);
    } finally {
      sending = false;
    }
  }
</script>

<Dialog bind:this={dialog} title="Suggest a seasonal version" titleId="{uid}-title" describedby="{uid}-lead" busy={sending} guard={!!version || !!query.trim()} class="suggest-seasonal" onsubmit={send}>
  <div class="form" data-testid="suggest-seasonal">
    <p class="lead" id="{uid}-lead">For an emote that is already on cyex.tv. The link goes to review on its own, and every one is approved by hand.</p>
    <div class="ui-field">
      <span class="ui-label" id="{uid}-orig">Original</span>
      <div class="picked" role="group" aria-labelledby="{uid}-orig">
        <span class="art">{#if ready(original)}<EmotePicture emote={original} shown={28} eager />{/if}</span>
        <span class="who"><bdi class="nm">{clean(original.name)}</bdi>{#if original.owner}<span class="sub">by <bdi>{clean(original.owner.displayName)}</bdi></span>{/if}</span>
      </div>
    </div>
    <div class="ui-field">
      <label class="ui-label" for="{uid}-season">Season</label>
      <select id="{uid}-season" class="ui-input" bind:value={season} disabled={sending}>
        {#each open_ as s (s.id)}<option value={s.key}>{s.name}</option>{/each}
      </select>
    </div>
    <EmotePicker bind:value={version} bind:query label="Seasonal version" placeholder="Search emotes on cyex.tv" exclude={[original.id]} disabled={sending} error={pickError}
      onescape={() => dialog.requestClose()} />
    {#if waiting && version}
      <p class="note" role="status" data-testid="emote-in-review"><span class="ui-chip pending">Emote in review</span><span><bdi>{clean(version.name)}</bdi> isn’t approved yet. The link waits until it is, then a moderator reviews the link.</span></p>
    {/if}
    {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  </div>
  {#snippet footer()}
    <button class="ui-btn ghost" type="button" disabled={sending} onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={sending || !season}>{sending ? 'Sending…' : 'Send for review'}</button>
  {/snippet}
</Dialog>

<style>
  :global(.suggest-seasonal) { width: min(480px, calc(100vw - 24px)); }
  p { margin: 0; }
  .form { display: grid; gap: 14px; min-width: 0; }
  .lead { font-size: var(--t-small); color: var(--muted); }
  .picked { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 6px 10px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--surface); }
  .art { flex: none; display: inline-grid; place-items: center; min-width: 32px; height: 28px; }
  .art :global(img) { display: block; height: 28px; width: auto; max-width: 56px; object-fit: contain; }
  .who { flex: 1; min-width: 0; display: grid; line-height: 1.3; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-size: var(--t-ui); }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .note { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; font-size: var(--t-small); color: var(--muted); }
  .note bdi { color: var(--text); font-weight: 600; }
</style>
