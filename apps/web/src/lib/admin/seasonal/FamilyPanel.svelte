<script lang="ts">
  // The family of the link's original: the copies of one emote (re-uploads, the same picture under
  // other names) that its seasonal versions stand for. A moderator adds a copy (picked by name, or
  // from the suggestions: the same file, or a close picture with a similar name), takes one out, or
  // merges another family in when the emote picked is already in one. Never automatic.
  import { gql } from '$lib/api';
  import EmotePicker, { type PickedEmote } from '$lib/components/EmotePicker.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import { ready } from '$lib/emote';
  import { clean } from '$lib/format';
  import type { EmoteFamilyFieldsFragment, EmoteFamilySuggestionsQuery } from '$lib/gql/graphql';
  import { ADD_EMOTE_FAMILY_MEMBER, EMOTE_FAMILY_SUGGESTIONS, MERGE_EMOTE_FAMILIES, REMOVE_EMOTE_FAMILY_MEMBER } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import { codeOf, seasonalMessage } from './links';

  type Props = {
    family: EmoteFamilyFieldsFragment;
    originalId: string;
    versionId: string;
    /** The family changed: the link's score may have too. */
    onchange: (f: EmoteFamilyFieldsFragment) => void;
  };
  let { family, originalId, versionId, onchange }: Props = $props();

  let picked = $state<PickedEmote | null>(null);
  let busy = $state(false);
  let problem = $state<string | null>(null);
  /** The emote picked is in another family: offer to merge it in. */
  let conflict = $state<{ id: string; name: string } | null>(null);
  let suggestions = $state<EmoteFamilySuggestionsQuery['emoteFamilySuggestions']>([]);
  const memberIds = $derived(family.members.map((m) => m.id));
  const shownSuggestions = $derived(suggestions.filter((s) => !memberIds.includes(s.emote.id) && s.emote.id !== versionId));

  $effect(() => {
    const id = originalId;
    suggestions = [];
    gql(EMOTE_FAMILY_SUGGESTIONS, { emoteId: id })
      .then((r) => id === originalId && (suggestions = r.emoteFamilySuggestions))
      .catch(() => {
        // No suggestions; adding by name still works.
      });
  });

  async function run(what: () => Promise<EmoteFamilyFieldsFragment>, done: string) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      onchange(await what());
      notify(done);
      return true;
    } catch (err) {
      problem = seasonalMessage(err);
      return codeOf(err);
    } finally {
      busy = false;
    }
  }

  async function add(e: { id: string; name: string }) {
    conflict = null;
    const out = await run(async () => (await gql(ADD_EMOTE_FAMILY_MEMBER, { emoteId: originalId, memberId: e.id })).addEmoteFamilyMember, `${clean(e.name)} is in the family now.`);
    if (out === true) picked = null;
    else if (out === 'family_conflict') conflict = e;
  }
  async function merge() {
    const c = conflict;
    if (!c) return;
    const out = await run(async () => (await gql(MERGE_EMOTE_FAMILIES, { intoEmoteId: originalId, fromEmoteId: c.id })).mergeEmoteFamilies, `Merged the family of ${clean(c.name)} into this one.`);
    if (out === true) {
      conflict = null;
      picked = null;
    }
  }
  function remove(e: { id: string; name: string }) {
    void run(async () => (await gql(REMOVE_EMOTE_FAMILY_MEMBER, { emoteId: e.id })).removeEmoteFamilyMember, `${clean(e.name)} left the family.`);
  }
</script>

<section class="adm-flat fam" aria-labelledby="fam-h">
  <header><h3 class="adm-label" id="fam-h">Family</h3><span class="n">{family.members.length}</span></header>
  <p class="ui-hint">Copies of the original. A seasonal version stands in for every one of them.</p>
  <ul class="rows">
    {#each family.members as m (m.id)}
      <li>
        <span class="art">{#if ready(m)}<EmotePicture emote={m} shown={28} />{/if}</span>
        <a class="nm" href="/emotes/{encodeURIComponent(m.id)}" target="_blank" rel="noopener"><bdi>{clean(m.name)}</bdi></a>
        {#if m.id === originalId}<span class="adm-flags"><span class="on">Original</span></span>
        {:else}<IconButton label="Remove {m.name} from the family" icon="x" size="s" disabled={busy} onclick={() => remove(m)} />{/if}
      </li>
    {/each}
  </ul>

  <div class="add">
    <EmotePicker bind:value={picked} label="Add a copy" placeholder="Search emotes on cyex.tv" exclude={[...memberIds, versionId]} disabled={busy} />
    {#if picked}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={() => picked && add(picked)}>Add to family</button>{/if}
  </div>
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
    {#if conflict}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={merge}>Merge its family into this one</button>{/if}
  {/if}

  {#if shownSuggestions.length}
    <h4 class="adm-label sub">Maybe copies</h4>
    <ul class="rows">
      {#each shownSuggestions as s (s.emote.id)}
        <li>
          <span class="art">{#if ready(s.emote)}<EmotePicture emote={s.emote} shown={28} />{/if}</span>
          <a class="nm" href="/emotes/{encodeURIComponent(s.emote.id)}" target="_blank" rel="noopener"><bdi>{clean(s.emote.name)}</bdi></a>
          <span class="adm-flags"><span class:on={s.sameFile}>{s.sameFile ? 'Same file' : s.similarity === null ? 'Similar name' : `${s.similarity}% similar`}</span></span>
          <button class="ui-btn ghost small" type="button" disabled={busy} onclick={() => add(s.emote)} aria-label="Add {s.emote.name} to the family">Add</button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .fam .ui-hint, .problem { margin: 0; }
  .rows { list-style: none; margin: 0; padding: 0; display: grid; }
  .rows li { display: flex; align-items: center; gap: 8px; min-height: 36px; padding: 2px 0; border-bottom: 1px solid var(--border); }
  .rows li:last-child { border-bottom: 0; }
  .art { flex: none; display: inline-grid; place-items: center; width: 36px; height: 28px; }
  .art :global(img) { display: block; max-height: 28px; max-width: 36px; width: auto; height: auto; object-fit: contain; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); font-weight: 600; color: var(--text); text-decoration: none; }
  @media (hover: hover) { .nm:hover { text-decoration: underline; text-underline-offset: 2px; } }
  .add { display: grid; gap: 6px; }
  .add > button { justify-self: start; }
  .sub { padding-top: 6px; }
  .problem { font-size: var(--t-small); color: var(--red); }
</style>
