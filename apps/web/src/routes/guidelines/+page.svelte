<script lang="ts">
  // /guidelines: what may be uploaded to cyex.tv, in plain language. The upload form links here
  // (in a new tab) and asks you to accept it. Each rule has an anchor, so a moderator's note or a
  // help answer can point at one (/guidelines#nsfw). Uses the cyex docs layout like /help, /terms,
  // and /privacy: the rules are listed in the index on the left and follow the reader.
  import '$lib/docs/docs.css';
  import { onMount } from 'svelte';
  import { initDocs } from '$lib/docs/behaviour';
  import RailLayout from '$lib/shell/RailLayout.svelte';
  import { count } from '$lib/format';
  import { loadStandingRules, standingRules } from '$lib/standing/live.svelte';

  type Rule = { id: string; title: string; body: string[] };
  const RULES: Rule[] = [
    {
      id: 'yours',
      title: 'Only upload work you have permission to use',
      body: [
        'Draw it yourself, commission it, or upload artwork with the creator’s permission. Don’t re-upload another artist’s emotes, subscriber badges, or channel graphics without asking.',
        'Game screenshots, show frames, and brand logos belong to their rights holders. A small edit of a well-known picture is usually fine unless a rights holder asks for removal; direct copies of an independent artist’s work are not.',
        'If something you created was uploaded without your permission, email abuse@cyex.tv and we’ll take it down.',
      ],
    },
    {
      id: 'hate',
      title: 'No hate speech or harassment',
      body: [
        'Don’t upload emotes that attack or demean people based on race, ethnicity, religion, gender, sexual orientation, disability, age, or nationality. This includes slurs, hate symbols, and coded dog whistles, even if misspelled, stylized, or hidden in a single frame.',
        'Don’t upload emotes intended to mock, threaten, dox, or incite harassment against a real person, streamer, or chatter.',
      ],
    },
    {
      id: 'nsfw',
      title: 'No NSFW or graphic content',
      body: [
        'Every emote on cyex.tv is meant to be safe for any stream, so there is no NSFW flag. Nudity, sexually explicit or suggestive content, fetish imagery, and gore aren’t allowed and will be removed.',
        'Sexualized content involving minors, or anyone depicted as a minor, is strictly prohibited, removed immediately, and reported to the relevant authorities.',
        'Twitch’s and Kick’s own community guidelines also apply in their chats.',
      ],
    },
    {
      id: 'private-info',
      title: 'No personal information',
      body: [
        'Don’t upload real names, addresses, phone numbers, photos of private individuals, screenshots of private messages, or anything else that identifies someone without their consent.',
      ],
    },
    {
      id: 'impersonation',
      title: 'No impersonation or misleading badges',
      body: [
        'Don’t upload emotes designed to pass as official cyex.tv, Twitch, Kick, moderator, staff, or another streamer’s badges or system notices. Fan art of a streamer is welcome when it’s clearly fan art.',
      ],
    },
    {
      id: 'harm',
      title: 'No illegal, dangerous, or seizure-inducing content',
      body: [
        'Don’t upload depictions of self-harm, suicide, illegal drug use, graphic violence, weapons aimed at the viewer, scams, ads, QR codes, or hidden links.',
        'Don’t upload flashing animations that could trigger photosensitive seizures. Avoid rapid high-contrast flashes across the frame (more than three per second).',
      ],
    },
    {
      id: 'readable',
      title: 'Keep it readable at chat size',
      body: [
        'Chat renders emotes at 28 px tall. Check the 1× preview before uploading: if fine detail or tiny text turns into a blur, crop closer or simplify it.',
        'Square and wide emotes (up to 4:1) work best; tall emotes scale down poorly. Trim empty padding and use a transparent background whenever possible.',
        'Zero-width emotes layer over the previous emote, so they must have a transparent background and shouldn’t be solid blocks that cover or break chat lines.',
      ],
    },
    {
      id: 'names',
      title: 'Use accurate names, tags, and avoid duplicates',
      body: [
        'The name is what chatters type, so keep it short, readable, and free of slurs. Use tags that describe what’s actually in the emote rather than unrelated trending keywords.',
        'Check search before uploading. Duplicate uploads may be kept out of search or merged into the existing emote so channels keep one canonical version.',
      ],
    },
  ];

  let root: HTMLDivElement;
  onMount(() => {
    void loadStandingRules();
    return initDocs(root, { filter: false });
  });
  // Upload standing quotes the live rules (ADR 0070). The page is prerendered with today's
  // numbers (the defaults), and swaps in the live ones once they load.
  const r = $derived(standingRules());
  const n = (x: number) => count(x).replace(/^-/, '−');
  const pts = (x: number) => `${n(x)} ${Math.abs(x) === 1 ? 'point' : 'points'}`;
  const ordinal = (x: number) => `${n(x)}${x % 100 >= 11 && x % 100 <= 13 ? 'th' : x % 10 === 1 ? 'st' : x % 10 === 2 ? 'nd' : x % 10 === 3 ? 'rd' : 'th'}`;
</script>

<svelte:head>
  <title>Emote guidelines - cyex.tv</title>
  <meta name="description" content="What you can upload to cyex.tv: original or permitted art, no hate or harassment, no NSFW content, no personal info, and emotes that read cleanly in chat." />
  <meta property="og:title" content="Emote guidelines" />
</svelte:head>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

<div class="docs guidelines" bind:this={root}>
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="Guidelines index">
      <details class="nav-toc">
        <summary>Contents</summary>
        <nav class="nav-scroll" aria-label="Contents">
          <div class="nav-group">
            <div class="nav-group-title"><span class="group-name">The rules</span><span class="group-count" aria-hidden="true">{RULES.length}</span></div>
            {#each RULES as r (r.id)}
              <a class="nav-item" href="#{r.id}"><span class="nav-label">{r.title}</span></a>
            {/each}
          </div>
          <div class="nav-group">
            <div class="nav-group-title"><span class="group-name">Review &amp; enforcement</span><span class="group-count" aria-hidden="true">5</span></div>
            <a class="nav-item" href="#review"><span class="nav-label">How review works</span></a>
            <a class="nav-item" href="#listing"><span class="nav-label">What gets listed publicly</span></a>
            <a class="nav-item" href="#standing"><span class="nav-label">Upload standing</span></a>
            <a class="nav-item" href="#personal"><span class="nav-label">Personal emotes</span></a>
            <a class="nav-item" href="#after"><span class="nav-label">Rule violations</span></a>
          </div>
        </nav>
      </details>
    </aside>
    {/snippet}

    <div class="docs-split">
    <div class="docs-body" id="rules" tabindex="-1">
      <header class="docs-title">
        <div>
          <h1>Emote guidelines</h1>
          <p>What’s allowed on cyex.tv. Moderators review uploads against these rules before they’re listed publicly or approved for personal sets. Uploads with instant approval and some imported emotes are listed first and checked when someone reports them.</p>
        </div>
      </header>

      {#each RULES as r, i (r.id)}
        <section class="guide rule" id={r.id} aria-labelledby="{r.id}-title">
          <p class="num" aria-hidden="true">Rule {i + 1}</p>
          <h2 id="{r.id}-title">{r.title}</h2>
          {#each r.body as p, j (j)}<p>{p}</p>{/each}
        </section>
      {/each}

      <section class="guide rule" id="review" aria-labelledby="review-title">
        <h2 id="review-title">How review works</h2>
        <p>Most uploads start unlisted. Public listing determines whether people can find an emote in search and browse; on your profile everyone sees it either way. Personal use has stricter rules because the emote can appear in other streamers’ chats. An emote can pass either review independently. If it’s denied, you’ll get a notification, with the reason if the moderator gave one.</p>
        <p>Unlisted emotes still work via direct link and in channel sets, while only emotes approved for personal use can go in a personal set. Ownership transfers are handled by staff only; if an emote needs to move to another account, contact support.</p>
      </section>

      <section class="guide rule" id="listing" aria-labelledby="listing-title">
        <h2 id="listing-title">What gets listed publicly</h2>
        <p>A public listing puts an emote in search, browse, and on your profile, where anyone can find it. Moderators approve the listing when the emote follows every rule above and is useful to other channels: it reads clearly at chat size, its name and tags describe it, and it isn’t a copy of an emote that’s already listed.</p>
        <p>Moderators don’t list emotes that flash or strobe, and take down the listing of ones they find. Fast, high-contrast flashes can set off seizures in people with photosensitive epilepsy, and a listed emote can end up in any chat.</p>
        <p>Emotes that only make sense in one community, rough drafts, and close variations of a listed emote are usually kept unlisted rather than removed. An unlisted emote still works by link and in channel sets.</p>
        <p>If you have instant approval, you can tick <strong>Keep unlisted</strong> when you upload an emote that might not be listed. It’s never sent for a public listing, so a listing decision on it can’t cost you points. Removing it for breaking the rules still costs {n(r.removedPenalty)}, as for any emote. You can ask for a public listing later from the emote’s page; it then goes through review like any upload.</p>
      </section>

      <section class="guide rule" id="standing" aria-labelledby="standing-title">
        <h2 id="standing-title">Upload standing</h2>
        <p>Every account has an upload standing in points, shown on its profile for anyone to see. Each upload a moderator approves for public listing adds {pts(r.step1Points)}, {n(r.step2Points)} from the {ordinal(r.step1UpTo + 1)} approval in a row, and {n(r.step3Points)} from the {ordinal(r.step2UpTo + 1)}. A listing that’s denied or unlisted takes {pts(r.deniedPenalty)}, and an emote removed by staff takes {n(r.removedPenalty)}; both start the streak again. {#if r.decayPoints > 0}Every {n(r.decayDays)} {r.decayDays === 1 ? 'day' : 'days'} without an upload or an import takes {n(r.decayPoints)}, so any upload keeps your standing, whether or not it has been reviewed yet; time alone never takes points below {n(r.decayFloor)}.{/if} Denials and removals can take points down to {n(r.floor)}.</p>
        <p>At {n(r.threshold)} points or more, your uploads get instant approval: their public listing is approved on upload, without waiting for review. Points go on above {n(r.threshold)}, so a later unlisting doesn’t have to take that away. Emotes approved instantly don’t earn points, nor do imported emotes. Personal use is still reviewed as usual.</p>
        <p>Staff can also give an account instant approval directly. While they do, its uploads are approved on upload and its standing is paused: nothing adds or takes points. When it ends, the standing carries on from where it was.</p>
      </section>

      <section class="guide rule" id="personal" aria-labelledby="personal-title">
        <h2 id="personal-title">Personal emotes</h2>
        <p>Personal emotes are approved much more strictly than public ones, similar to how Twitch approves subscriber emotes. A personal emote shows in every chat you talk in, so it has to read clearly at small sizes and suit any channel.</p>
        <p>An emote is only reviewed for personal use once it’s in at least 5 channels’ emote sets. Until then its personal use stays pending, and it works in channel sets as usual.</p>
        <p>Personal emotes can’t be wider than 3:1. A wider emote is denied for personal use straight away, though it can still be listed publicly and used in channel sets.</p>
      </section>

      <section class="guide rule after" id="after" aria-labelledby="after-title">
        <h2 id="after-title">Rule violations</h2>
        <p>If an upload breaks these guidelines, a moderator will deny its public listing, delete it or take it down, and you’ll get a notification, usually with the reason. An emote whose listing is denied stays unlisted and can still be used. Taken-down emotes stop showing in chat, their files are deleted, and their hashes are blocklisted from re-upload.</p>
        <p>Re-uploading removed emotes, dodging bans, or repeatedly breaking the rules can restrict your account from uploading or using cyex.tv. You can report any emote from its page.</p>
        <p>These guidelines apply alongside our <a href="/terms">Terms of service</a> and may change as cyex.tv does; important changes are announced on the site. The version on this page is the one that counts.</p>
      </section>

      <p class="docs-end">Questions about a rule? See <a href="/help">Help</a>. Need to report copyright or privacy abuse? Email <a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a>.</p>
    </div>

    <aside class="dp-panel" aria-label="Guidelines panel">
      <section class="dp-sec" aria-labelledby="gp-glance">
        <h2 class="dp-label" id="gp-glance">At a glance</h2>
        <dl class="dp-facts">
          <div class="dp-fact"><dt>Rules</dt><dd class="mono">{RULES.length}</dd></div>
          <div class="dp-fact"><dt>NSFW</dt><dd>Not allowed</dd></div>
          <div class="dp-fact"><dt>Reviewed by</dt><dd>Moderators</dd></div>
          <div class="dp-fact"><dt>Default status</dt><dd>Unlisted</dd></div>
          <div class="dp-fact"><dt>Takedowns</dt><dd><a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a></dd></div>
        </dl>
      </section>
      <section class="dp-sec" aria-labelledby="gp-more">
        <h2 class="dp-label" id="gp-more">Related</h2>
        <ul class="dp-rows">
          <li><a class="dp-row" href="/upload"><span>Upload an emote</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/help"><span>Help</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/terms"><span>Terms of service</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/privacy"><span>Privacy policy</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/takedowns"><span>Takedowns</span>{@render chev()}</a></li>
        </ul>
      </section>
    </aside>
    </div>
  </RailLayout>
</div>

<style>
  .guidelines .rule { max-width: var(--measure); margin: 0; padding: 22px 0; border-bottom: 1px solid var(--border); }
  .guidelines .rule:first-of-type { border-top: 1px solid var(--border); }
  .guidelines .num { margin: 0 0 4px; font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 500; text-transform: uppercase; letter-spacing: .06em; color: var(--dim); font-variant-numeric: tabular-nums; }
  .guidelines .rule h2 { margin: 0 0 10px; }
  .guidelines .rule p:not(.num) { margin: 0 0 8px; line-height: 1.65; color: var(--muted); }
  .guidelines .rule p:last-child { margin-bottom: 0; }
</style>
