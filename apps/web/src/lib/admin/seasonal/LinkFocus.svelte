<script lang="ts">
  // One seasonal link at a time: its place in the section with previous and next, the original and
  // the version side by side (dark or light chat), the similarity, the facts, where it stands
  // (first approval given, low score, reported), the reports, the family, and the verdict bar:
  // Reject (or Pull for a reported link), Change, Approve (or Keep). Approving a link with a low
  // score takes two different moderators: the button says "1 of 2" and then "2 of 2".
  import Icon from '$lib/components/Icon.svelte';
  import { clean, count, dateTime } from '$lib/format';
  import type { EmoteFamilyFieldsFragment, SeasonalLinkQuery } from '$lib/gql/graphql';
  import Compare from './Compare.svelte';
  import FamilyPanel from './FamilyPanel.svelte';
  import LinkFacts from './LinkFacts.svelte';
  import SimilarityMeter from './SimilarityMeter.svelte';
  import type { Verdict } from './keys';
  import { approveBlock, approveLabel, isOwn, isReported, verdictOpen, type Link } from './links';

  type Detail = NonNullable<SeasonalLinkQuery['seasonalLink']>;
  type Props = {
    link: Link;
    detail: Detail | null;
    ownerSince: string | null;
    me: string | null;
    myName: string | null;
    place: number;
    total: number;
    hasPrev: boolean;
    hasNext: boolean;
    busy: boolean;
    onprev: () => void;
    onnext: () => void;
    onverdict: (v: Verdict) => void;
    onchange: () => void;
    onfamily: (f: EmoteFamilyFieldsFragment) => void;
  };
  let { link: l, detail, ownerSince, me, myName, place, total, hasPrev, hasNext, busy, onprev, onnext, onverdict, onchange, onfamily }: Props = $props();

  const reported = $derived(isReported(l));
  const on = (v: Verdict) => !busy && verdictOpen(l, v, me);
  const blocked = $derived(approveBlock(l, me));
  const version = $derived(clean(l.version?.name ?? 'Deleted emote'));
  const original = $derived(clean(l.original?.name ?? 'a deleted emote'));
  const season = $derived(clean(l.season.name));
  const approvedBy = $derived(
    l.firstReviewer && l.secondReviewer ? `${clean(l.firstReviewer.displayName)} and ${clean(l.secondReviewer.displayName)}` : l.decidedBy ? clean(l.decidedBy.displayName) : '',
  );
  const openReports = $derived(detail?.reports.filter((r) => r.state === 'open') ?? []);
</script>

<div class="focus" data-focus-view>
  <nav class="nav" aria-label="Link">
    <button class="ui-btn ghost small" type="button" disabled={!hasPrev} onclick={onprev} aria-label="Previous link" title="Previous (K)" aria-keyshortcuts="K ArrowLeft"><Icon name="chevron-left" size={15} /><span class="w">Previous</span></button>
    <span class="place adm-num" aria-live="polite"><b>{count(place)}</b> / {count(total)}</span>
    <button class="ui-btn ghost small" type="button" disabled={!hasNext} onclick={onnext} aria-label="Next link" title="Next (J)" aria-keyshortcuts="J ArrowRight"><span class="w">Next</span><Icon name="chevron-right" size={15} /></button>
    <h2 class="title"><bdi>{version}</bdi> <span class="as">as the {season} version of</span> <bdi>{original}</bdi></h2>
  </nav>

  <div class="cols">
    <div class="main">
      <Compare original={l.original} version={l.version} {season} />
      <SimilarityMeter score={l.similarity} nearIdentical={l.nearIdentical} />
      {#if detail?.family && l.original && l.version}
        <FamilyPanel family={detail.family} originalId={l.original.id} versionId={l.version.id} onchange={onfamily} />
      {/if}
    </div>
    <div class="side">
      <LinkFacts link={l} familySize={detail?.family.members.length ?? null} {ownerSince} />

      <div class="notes" aria-live="polite">
        {#if l.state === 'APPROVED' && !reported}
          <p class="note ok"><Icon name="check" size={16} /><span><b>Link approved.</b> <bdi>{version}</bdi> is the {season} version of <bdi>{original}</bdi>{approvedBy ? `, approved by ${approvedBy}` : ''}.</span></p>
        {:else if l.state === 'REJECTED'}
          <p class="note"><Icon name="x" size={16} /><span><b>Link rejected.</b> <bdi>{version}</bdi> itself is unaffected: it stays a normal emote.{l.reason ? ` Reason: ${clean(l.reason)}` : ''}</span></p>
        {:else if l.state === 'PENDING' && l.firstReviewer}
          <p class="note warn"><Icon name="users" size={16} /><span><b>Needs a second moderator.</b> <bdi>{clean(l.firstReviewer.displayName)}</bdi> approved it{l.firstReviewedAt ? ` on ${dateTime(l.firstReviewedAt)}` : ''}. {l.firstReviewer.id === me ? 'A different moderator has to give the second approval.' : 'Your approval completes the link.'}</span></p>
        {:else if l.state === 'PENDING' && l.needsSecond}
          <p class="note bad"><Icon name="users" size={16} /><span><b>{l.similarity === null ? 'No similarity score.' : 'Low similarity.'}</b> Approving needs two moderators. Check that it is the same character.</span></p>
        {/if}
        {#if reported}
          <p class="note bad"><Icon name="flag" size={16} /><span><b>Reported, so pulled.</b> Hidden from the emote page until a moderator keeps it or pulls the link for good.</span></p>
        {/if}
        {#if blocked && !(l.firstReviewer && l.firstReviewer.id === me)}
          <p class="note bad"><Icon name="ban" size={16} /><span>{blocked}</span></p>
        {/if}
      </div>

      {#if openReports.length}
        <section class="adm-flat" aria-labelledby="rep-h">
          <header><h3 class="adm-label" id="rep-h">Reports</h3><span class="n">{openReports.length}</span></header>
          <ul class="reports">
            {#each openReports as r (r.id)}
              <li><p class="why">{clean(r.reason)}</p><p class="ui-hint"><bdi>{clean(r.reporter?.displayName ?? 'Someone')}</bdi> · <span class="adm-num">{dateTime(r.createdAt)}</span></p></li>
            {/each}
          </ul>
        </section>
      {/if}
      <p class="ui-hint">Rejecting removes only the link, never the emote, and never counts against the uploader. Replacing the version’s picture sends the link back to review.</p>
    </div>
  </div>

  <div class="bar" role="region" aria-label="Verdict for {version}">
    {#if reported}
      <button class="ui-btn danger small" type="button" disabled={!on('pull')} onclick={() => onverdict('pull')} aria-keyshortcuts="R"><Icon name="x" size={15} />Pull link<kbd>R</kbd></button>
    {:else}
      <button class="ui-btn danger small" type="button" disabled={!on('reject')} onclick={() => onverdict('reject')} aria-keyshortcuts="R"><Icon name="x" size={15} />Reject link<kbd>R</kbd></button>
    {/if}
    <span class="gap"></span>
    {#if !reported && l.state === 'PENDING' && blocked}<span class="ui-hint blocked" id="approve-why">{blocked}</span>
    {:else if myName}<span class="ui-hint who">Reviewing as <b><bdi>{clean(myName)}</bdi></b></span>{/if}
    <button class="ui-btn secondary small" type="button" disabled={busy || isOwn(l, me) || l.state === 'REJECTED'} onclick={onchange}><Icon name="link" size={15} />Change</button>
    {#if reported}
      <button class="ui-btn primary small" type="button" disabled={!on('keep')} onclick={() => onverdict('keep')} aria-keyshortcuts="A"><Icon name="check" size={15} />Keep link<kbd>A</kbd></button>
    {:else if l.state === 'PENDING'}
      <button class="ui-btn primary small" type="button" disabled={!on('approve')} aria-describedby={blocked ? 'approve-why' : undefined} onclick={() => onverdict('approve')} aria-keyshortcuts="A"><Icon name="check" size={15} />{approveLabel(l)}<kbd>A</kbd></button>
    {/if}
  </div>
</div>

<style>
  .focus { display: grid; gap: 12px; min-width: 0; container-type: inline-size; }
  .nav { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-width: 0; min-height: 40px; }
  .place { padding: 0 4px; color: var(--muted); white-space: nowrap; }
  .place b { color: var(--text); font-weight: 600; }
  .title { flex: 1 1 240px; min-width: 0; margin: 0 0 0 8px; font-size: var(--t-ui); font-weight: 700; overflow-wrap: anywhere; }
  .as { font-weight: 400; color: var(--muted); }

  .cols { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-items: start; }
  .main, .side { display: grid; gap: 12px; min-width: 0; }
  @container (min-width: 900px) { .cols { grid-template-columns: minmax(0, 1fr) minmax(300px, 360px); gap: 24px; } }

  .notes { display: grid; gap: 8px; }
  .notes:empty { display: none; }
  .note { display: flex; gap: 8px; align-items: flex-start; margin: 0; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius); font-size: var(--t-small); }
  .note > :global(svg) { flex: none; margin-top: 1px; color: var(--muted); }
  .note b { font-weight: 600; }
  .note.ok > :global(svg) { color: var(--green); }
  .note.warn { border-color: color-mix(in srgb, var(--yellow) 45%, transparent); }
  .note.warn > :global(svg) { color: var(--yellow); }
  .note.bad { border-color: color-mix(in srgb, var(--red) 45%, transparent); }
  .note.bad > :global(svg) { color: var(--red); }
  .reports { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .reports p { margin: 0; }
  .why { font-size: var(--t-small); overflow-wrap: anywhere; }
  .side > .ui-hint { margin: 0; }

  /* The verdict bar sticks to the foot of the window while the column scrolls. */
  .bar { position: sticky; bottom: 0; z-index: 2; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin: 0 calc(-1 * var(--page-pad)); padding: 10px var(--page-pad);
    border-top: 1px solid var(--border); background: var(--bg); }
  .gap { flex: 1; }
  .who b { color: var(--text); font-weight: 600; }
  .blocked { flex: 1 1 160px; min-width: 0; text-align: right; text-wrap: balance; }
  .bar kbd { margin-left: 6px; font-family: var(--font-mono); font-size: 11px; opacity: .7; }
  :global(html[data-input='touch']) .bar kbd { display: none; }
  @container (max-width: 520px) {
    .w, .who { display: none; }
    .bar kbd { display: none; }
  }
</style>
