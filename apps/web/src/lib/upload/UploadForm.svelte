<script lang="ts">
  // The upload form inside the site-wide upload dialog (UploadDialog), one image at a time
  // (owner, 2026/11/22: the upload is a dialog again, /upload and /me/upload are gone).
  //   left   the form: Uploading as (a small select, only when you may upload for an account you
  //          edit, ADR 0014; `upload.for` picks one; over the buttons a line then says who will own
  //          the emote, by login, whenever that isn't you), Name (from the file name until typed), Tags
  //          (TagInput chips), the two flags a creator sets (Overlaying = zero-width, Private =
  //          only your own channel; there is no listing choice: every upload starts unlisted and in
  //          review, moderators approve the public listing and personal use separately, ADR 0039;
  //          NSFW emotes aren't allowed), how many of yours wait for review, "I accept
  //          the rules and guidelines" (the link opens /guidelines in a new tab), Discard and
  //          Upload.
  //   right  a large drop zone with Browse files; once an image is in, its preview at the sizes
  //          cyex.tv makes (1x to 4x, at most 128 px tall), and our limits under it.
  // Files are checked in the browser first (type, 8 MB, 1000 × 1000 px). The upload shows its
  // progress and can be cancelled; one that sends nothing for 30 s stalls (UPLOAD_STALL_MS). A
  // refusal is said in words and the image stays to fix or retry. A file whose bytes are already a
  // public emote says "Looks like <emote>" (same-file.ts). On Upload the API checks the picture once
  // more (duplicate check, owner 2026/12/11): the same file or pixels as someone else's emote is turned
  // down (`duplicate_emote`, its match shown); one 90% alike or more pauses the upload on "Looks like an
  // existing emote" with up to 3 previews, and Upload anyway sends it again (`upload_anyway`). Your own
  // emotes and a seasonal version's family never count. When it goes
  // through, the dialog closes and the new emote's page opens. A file the rules turn down (a video,
  // too big, too many frames) offers "Open in editor" (the dialog's other mode, `onedit`),
  // and so does any picked image, to crop or cut it first.
  // "Seasonal version" (ADR 0063): the upload is the holiday version of an emote already on
  // cyex.tv. Ticked, it asks for the season and the original (EmotePicker) and shows the two side by
  // side; it makes the upload public (no Private, no Keep unlisted: the API refuses those) and
  // never instantly approved: the emote is reviewed first, then the link on its own ("Emote in
  // review" until the emote is approved). Off, with the API's reason, when `seasonalPermit` says no.
  import { tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { ApiError, gql, uploadEmote, type EmoteVisibility, type SimilarEmote, type UploadFlags } from '$lib/api';
  import { SEASONAL_PERMIT, SEASONS, UPLOAD_QUOTA } from '$lib/queries';
  import EmotePicker, { type PickedEmote } from '$lib/components/EmotePicker.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { ready } from '$lib/emote';
  import { permitReason, type Season, type SeasonalPermit } from '$lib/components/emote/seasonal.svelte';
  import { quotaView, type Quota } from './quota';
  import Icon from '$lib/components/Icon.svelte';
  import TagInput from '$lib/components/TagInput.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import { loginsLine } from '$lib/components/user-filter';
  import { bytes, clean, iso } from '$lib/format';
  import { quiet } from '$lib/quiet';
  import { editorOf, profileOf, type Grant } from '$lib/profile/data.svelte';
  import { emoteCan, uploadTargets } from '$lib/tool/editors';
  import { session } from '$lib/tool/session.svelte';
  import { TAG_MAX, UPLOAD_ACCEPT, cleanTag, fileProblem, nameFromFile, tagsProblem, uploadProblem } from '$lib/rules';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { avifInfo, readBytes, typedPicture, untyped } from '$lib/picture-file';
  import { checkAvif } from '$lib/avif-support';
  import EmoteFlags from '$lib/tool/EmoteFlags.svelte';
  import LocalPreview from '$lib/tool/LocalPreview.svelte';
  import LeaveGuard from '$lib/tool/LeaveGuard.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import LimitNote from '$lib/components/LimitNote.svelte';
  import Thumb from '$lib/tool/Thumb.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { sameFileEmotes, sameFileLine, type SameFileEmote } from './same-file';
  import { DEFAULT_EMOTE_CAPS, MIN_EMOTE_HEIGHT, upload, uploadLimits, type EmoteCaps } from './upload.svelte';
  // What the editor opens besides these (lib/editor/sniff.ts EDITOR_ACCEPT); written out so the
  // quick form doesn't load any of the editor's code.
  const EDITOR_EXTRA = 'image/*,video/mp4,video/webm,video/quicktime,.mp4,.m4v,.mov,.webm,.avif';

  type Props = {
    /** Sending right now (the dialog won't close while it is). */
    busy?: boolean;
    onclose?: () => void;
    /** Opens the file in the editor (the dialog's other mode). */
    onedit?: (file: File) => void;
    /** The account's caps once `uploadQuota` answers (the editor checks against them too). */
    caps?: EmoteCaps | null;
  };
  let { busy = $bindable(false), onclose, onedit, caps: capsOut = $bindable(null) }: Props = $props();
  const uid = $props.id();

  type Picked = { file: File; url: string; width: number; height: number; sizeError: string | null; same: SameFileEmote[]; unseen?: boolean };
  let picked = $state<Picked | null>(null);
  let name = $state('');
  let prefilled = $state('');
  let tags = $state<string[]>([]);
  let zeroWidth = $state(false);
  let visibility = $state<EmoteVisibility>('PUBLIC');
  // Keep unlisted (ADR 0041, amendment 2): offered only when the account the upload goes to has
  // instant approval (`uploadQuota.instantApproval`).
  let keepUnlisted = $state(false);
  // A seasonal version: the season's key and the original; the permit and seasons once asked.
  let seasonalOn = $state(false);
  let seasonKey = $state('');
  let original = $state<PickedEmote | null>(null);
  let originalQuery = $state('');
  let permit = $state<SeasonalPermit | null>(null);
  let seasons = $state<Season[]>([]);
  let accepted = $state(false);
  let tried = $state(false);
  let over = $state(false);
  let note = $state<string | null>(null);
  let error = $state<string | null>(null);
  // `looks_like_existing`: the picture is 90% or more like these emotes (never your own). The upload
  // waits; "Upload anyway" sends it again with `upload_anyway`, which also dismisses this.
  let lookalikes = $state<SimilarEmote[] | null>(null);
  // `duplicate_emote`: the same picture as these emotes; refused, so the image has to change.
  let sameAs = $state<SimilarEmote[]>([]);
  let progress = $state(0);
  let input: HTMLInputElement;
  let browse = $state<HTMLButtonElement>();
  let nameInput = $state<HTMLInputElement>();
  let acceptBox = $state<HTMLInputElement>();
  // Uploading without the rules box: nothing is added to the form; the line flashes red once, on every try.
  let flash = $state(false);
  let refusals = $state(0);
  async function flashAccept() {
    refusals += 1;
    flash = false;
    await tick();
    void acceptBox?.offsetWidth; // so a second try in a row starts the flash over
    flash = true;
  }
  let running: AbortController | null = null;

  let grants = $state<readonly Grant[] | null>(null);
  let grantsFailed = $state(false);
  function loadGrants() {
    grantsFailed = false;
    void quiet(editorOf().then((g) => (grants = g)), 'upload-as list', () => (grantsFailed = true));
  }
  $effect(() => {
    if (session.me) loadGrants();
  });
  $effect(() => {
    if (!session.me) return;
    void quiet(gql(SEASONAL_PERMIT, {}).then((r) => (permit = r.seasonalPermit)), 'seasonal permit');
    void quiet(
      gql(SEASONS, {}).then((r) => {
        seasons = r.seasons.filter((x) => !x.retired);
        if (!seasons.some((x) => x.key === seasonKey)) seasonKey = seasons[0]?.key ?? '';
      }),
      'seasons',
    );
  });
  const permitWhy = $derived(permitReason(permit));
  const seasonName = $derived(seasons.find((x) => x.key === seasonKey)?.name ?? 'seasonal');
  const seasonal = $derived(seasonalOn && !!permit?.allowed);
  const originalError = $derived(tried && seasonal && !original ? 'Pick the original emote.' : null);
  /** Ticking it makes the upload public: the API refuses a private or kept-unlisted seasonal version. */
  function toggleSeasonal(on: boolean) {
    seasonalOn = on;
    if (on) {
      visibility = 'PUBLIC';
      keepUnlisted = false;
    }
  }
  const me = $derived(session.me ? { id: session.me.id, displayName: session.me.identities[0]?.displayName ?? 'You' } : null);
  const targets = $derived(uploadTargets(me, grants));
  let as = $state<string | null>(null);
  // Your own account unless you picked another, or the dialog was opened for one you may upload for.
  const owner = $derived(targets.find((t) => t.id === (as ?? upload.for)) ?? targets[0] ?? null);
  const forOther = $derived(!!owner && !owner.self);
  // The other account's logins: its display name can be anyone's, yours included.
  const otherId = $derived(forOther ? owner!.id : null);
  let logins = $state<{ of: string; text: string } | null>(null);
  let loginsFailed = $state(false);
  function loadLogins(id: string) {
    loginsFailed = false;
    void quiet(profileOf(id).then((p) => (logins = { of: id, text: loginsLine(p?.identities ?? []) })), 'upload owner', () => (loginsFailed = true));
  }
  $effect(() => {
    if (otherId) loadLogins(otherId);
  });
  /** Where an upload opens: its page; a private one you may not see, the account it went to. */
  const openHref = (id: string) =>
    !forOther || visibility !== 'PRIVATE' || emoteCan(grants, owner?.id, session.me?.id, 'EMOTE_MANAGE') ? `/emotes/${encodeURIComponent(id)}` : `/users/${encodeURIComponent(owner!.id)}`;

  // Where the account picked stands with emotes waiting for review; null until read.
  let quota = $state<Quota | null>(null);
  let quotaFor = 0;
  function loadQuota() {
    const id = owner?.id;
    if (!session.me || !id) return;
    const mine = ++quotaFor;
    void quiet(
      gql(UPLOAD_QUOTA, { ownerId: forOther ? id : null }).then((r) => {
        if (mine === quotaFor) quota = r.uploadQuota;
      }),
      'upload quota',
    );
  }
  $effect(() => {
    void owner?.id;
    quota = null;
    loadQuota();
  });
  const room = $derived(quotaView(quota, forOther));
  const instant = $derived(!!quota?.instantApproval);
  const keeping = $derived(instant && keepUnlisted && !seasonal);
  // The caps for this account, as the API says them (`uploadQuota`); the built-in numbers until then.
  const caps = $derived(quota ? { maxBytes: quota.maxBytes, maxSide: quota.maxSide, maxFrames: quota.maxFrames, maxFps: quota.maxFps, maxAspect: quota.maxAspect, maxTall: quota.maxTall ?? DEFAULT_EMOTE_CAPS.maxTall } : DEFAULT_EMOTE_CAPS);
  $effect(() => {
    capsOut = quota ? caps : null;
  });

  const fileError = $derived(picked ? (fileProblem(picked.file, caps.maxBytes) ?? picked.sizeError) : null);
  const nameError = $derived(tried || name !== prefilled ? liveNameProblem(name) : null);
  const tagError = $derived(tagsProblem(tags));
  const NAME_MAX = 100;
  const dirty = $derived(!!picked || !!name.trim() || tags.length > 0 || seasonalOn);

  $effect(() => () => {
    if (picked) URL.revokeObjectURL(picked.url);
  });

  /** Reads the picture's size, so a too-big or unreadable file is named before the upload. */
  async function measure(p: Picked) {
    if (fileProblem(p.file, caps.maxBytes)) return;
    // An AVIF's header says the size as the server checks it (crop and turn), so it wins.
    const info = p.file.type === 'image/avif' ? avifInfo(await readBytes(p.file)) : null;
    try {
      const bmp = await createImageBitmap(p.file);
      sized(p, info?.width ?? bmp.width, info?.height ?? bmp.height);
      bmp.close();
    } catch {
      // A browser that decodes AVIF has just found this one broken.
      if (p.file.type !== 'image/avif' || (await checkAvif())) {
        if (picked?.url === p.url) picked.sizeError = 'Couldn’t read that file as a picture.';
        return;
      }
      // This one can't decode any: the size from its header, else the server decides.
      if (picked?.url !== p.url) return;
      picked.unseen = true;
      if (info) sized(p, info.width, info.height);
    }
  }

  function sized(p: Picked, width: number, height: number) {
    if (picked?.url !== p.url) return;
    picked.width = width;
    picked.height = height;
    if (width > caps.maxSide || height > caps.maxSide) picked.sizeError = `This picture is ${width} × ${height} px. The most allowed is ${caps.maxSide} × ${caps.maxSide} px.`;
    else if (width > height * caps.maxAspect) picked.sizeError = `This picture is ${width} × ${height} px. Emotes can be at most ${caps.maxAspect} times as wide as tall (${caps.maxAspect}:1).`;
    else if (height > width * caps.maxTall) picked.sizeError = `This picture is ${width} × ${height} px. Emotes can be at most ${caps.maxTall} times as tall as wide (1:${caps.maxTall}).`;
  }

  /** Asks whether the file is already a public emote; quietly. */
  async function checkSame(p: Picked) {
    if (!session.me || fileProblem(p.file, caps.maxBytes)) return;
    const found = await sameFileEmotes(p.file);
    if (picked?.url === p.url && found.length) picked.same = found;
  }

  /** Takes the image to upload (the first one, when several are dropped). */
  export function add(list: FileList | File[] | null | undefined) {
    if (!list?.length || busy) return;
    const first = list[0];
    const count = list.length;
    // A file the system names no type for gets it from its bytes before anything checks it.
    if (untyped(first)) void typedPicture(first).then((file) => take(file, count));
    else take(first, count);
  }

  function take(file: File, count: number) {
    note = count > 1 ? `Only one image at a time. Loaded ${file.name}; the other ${count === 2 ? 'one was' : `${count - 1} were`} skipped.` : null;
    if (picked) URL.revokeObjectURL(picked.url);
    const next: Picked = { file, url: URL.createObjectURL(file), width: 0, height: 0, sizeError: null, same: [] };
    picked = next;
    error = null;
    lookalikes = null;
    sameAs = [];
    progress = 0;
    // The name follows the file until you type your own.
    if (!name.trim() || name === prefilled) {
      name = nameFromFile(file.name);
      prefilled = name;
    }
    void measure(next);
    void checkSame(next);
  }

  /** Empties the form: the image, name, tags and flags. Nothing to discard closes the dialog. */
  export function discard() {
    if (busy) return;
    if (!dirty) {
      onclose?.();
      return;
    }
    if (picked) URL.revokeObjectURL(picked.url);
    picked = null;
    name = '';
    prefilled = '';
    tags = [];
    zeroWidth = false;
    visibility = 'PUBLIC';
    keepUnlisted = false;
    seasonalOn = false;
    original = null;
    originalQuery = '';
    tried = false;
    note = null;
    error = null;
    lookalikes = null;
    sameAs = [];
    progress = 0;
    queueMicrotask(() => browse?.focus());
  }

  function drop(e: DragEvent) {
    e.preventDefault();
    // The dialog around the form takes drops too: one drop is one add, not two.
    e.stopPropagation();
    over = false;
    add(e.dataTransfer?.files);
  }

  function cancel() {
    running?.abort();
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    tried = true;
    error = null;
    if (!picked) {
      browse?.focus();
      return;
    }
    if (fileError) return;
    if (liveNameProblem(name) || tagError) {
      nameInput?.focus();
      return;
    }
    if (seasonal && !original) {
      document.getElementById(`upload-${uid}`)?.querySelector<HTMLElement>('.seasonal input[role="combobox"]')?.focus();
      return;
    }
    if (!accepted) {
      acceptBox?.focus();
      void flashAccept();
      return;
    }
    if (room?.full) return;
    await send(false);
  }

  /** Sends the upload; `anyway` confirms one that looked like an existing emote. */
  async function send(anyway: boolean) {
    if (busy || !picked) return;
    lookalikes = null;
    sameAs = [];
    error = null;
    busy = true;
    progress = 0;
    running = new AbortController();
    try {
      const link: Partial<Pick<UploadFlags, 'seasonalSeason' | 'seasonalOriginal'>> = seasonal && original ? { seasonalSeason: seasonKey, seasonalOriginal: original.id } : {};
      const made = await uploadEmote(picked.file, name.trim(), tags, { zeroWidth, visibility: link.seasonalSeason ? 'PUBLIC' : visibility, keepUnlisted: keeping, ...(anyway ? { uploadAnyway: true } : {}), ...link }, (p) => (progress = p), forOther ? owner!.id : null, {
        signal: running.signal,
      });
      // A seasonal version is never approved on upload: the emote first, then its link (owner rule, 2026/12/09).
      const after = link.seasonalSeason
        ? `It’s in review. Once a moderator approves it, the ${seasonName} link to ${iso(clean(original!.name))} is reviewed on its own.`
        : keeping ? 'It stays unlisted, as you chose.' : instant ? 'It’s listed now.' : 'It’s unlisted until a moderator approves it.';
      notify(`${iso(made.name)} uploaded${forOther ? ` for ${iso(clean(owner!.displayName))}` : ''}. ${after}`);
      const href = openHref(made.id);
      busy = false;
      accepted = false;
      discard();
      onclose?.();
      await goto(href);
    } catch (err) {
      if (err instanceof ApiError && err.code === 'looks_like_existing' && err.matches.length) {
        lookalikes = err.matches;
      } else if (!(err instanceof ApiError && err.code === 'aborted')) {
        if (err instanceof ApiError && err.code === 'duplicate_emote') sameAs = err.matches;
        error = err instanceof ApiError ? uploadProblem(err.code, err.message, picked.file.type) : 'Couldn’t upload the emote. Try again.';
        if (err instanceof ApiError && err.code === 'too_many_pending') loadQuota();
      }
    } finally {
      busy = false;
      running = null;
    }
  }
</script>

<!-- Closing or reloading the tab loses the image; the dialog keeps it while you browse. -->
<LeaveGuard dirty={busy || !!picked} inApp={false} what={busy ? 'the upload in progress' : 'the image you selected'} />

<form class="up" id="upload-{uid}" onsubmit={submit} novalidate>
    <div class="fields">
    {#if targets.length > 1}
      <div class="ui-field as">
        <label class="ui-label" for="upload-as-{uid}">Uploading as</label>
        <!-- Your own account is marked with the accent star in the field (a tooltip says so), not a "(you)". -->
        <div class="as-pick" class:mine={owner?.self}>
          {#if owner?.self}<span class="mine-mark" data-testid="own-account"><Icon name="star" size={14} /><span class="mine-tip" aria-hidden="true">Your account</span></span>{/if}
          <select id="upload-as-{uid}" class="ui-input" value={owner?.id} onchange={(e) => (as = e.currentTarget.value)} disabled={busy} aria-describedby="as-hint-{uid}">
            {#each targets as t (t.id)}<option value={t.id}>{clean(t.displayName)}</option>{/each}
          </select>
        </div>
        {#if !forOther}<span class="sr-only" id="as-hint-{uid}">Your account. You own what you upload.</span>{/if}
      </div>
    {/if}
    {#if grantsFailed}
      <RetryNote onretry={loadGrants}>Couldn’t load the accounts you can upload for. You can still upload as yourself.</RetryNote>
    {/if}

    <div class="ui-field named">
      <span class="head"><label class="ui-label" for="upload-name-{uid}">Name</label><InfoTip label="Name" text="What people type in chat. No spaces." id="name-tip-{uid}" /></span>
      <input bind:this={nameInput} id="upload-name-{uid}" class="ui-input" bind:value={name} maxlength={NAME_MAX} autocomplete="off" spellcheck="false" placeholder="catJAM"
        disabled={busy} aria-invalid={nameError ? 'true' : undefined} aria-describedby={nameError || name.length >= NAME_MAX ? `name-hint-${uid}` : `name-tip-${uid}`} />
      {#if nameError}<span class="ui-error" id="name-hint-{uid}">{nameError}</span>
      {:else if name.length >= NAME_MAX}<LimitNote value={name} max={NAME_MAX} id="name-hint-{uid}" />{/if}
    </div>

    <div class="ui-field">
      <TagInput label="Tags" showLabel {tags} onchange={(t) => (tags = t)} max={TAG_MAX} clean={cleanTag} placeholder="cat, dance"
        beside tip="Press Enter or type a comma to add one." disabled={busy} id="upload-tags-{uid}" />
      {#if tagError}<span class="ui-error">{tagError}</span>{/if}
    </div>

    <div class="options">
    <EmoteFlags id="up-{uid}" bind:zeroWidth bind:visibility compact disabled={busy} privateLocked={seasonal ? 'A seasonal version is public' : null} />
    {#if instant}
      <!-- Only with instant approval, so it stands apart from the flags everyone has. -->
      <div class="keep-row apart" data-testid="keep-unlisted">
      <label class="keep-check" for="keep-{uid}">
        <input id="keep-{uid}" type="checkbox" data-testid="flag-keep-unlisted" checked={keeping} disabled={busy || seasonal} aria-describedby="keep-tip-{uid}" onchange={(e) => (keepUnlisted = e.currentTarget.checked)} />
        <strong>Keep unlisted</strong>
      </label>
      <InfoTip label="Keep unlisted" text="Stays out of search. It still works by link and in channel sets." id="keep-tip-{uid}" />
      </div>
    {/if}
    </div>
    <div class="foot">
      <p class="ui-hint review-note" class:two={instant} data-testid="review-note">
        {#if seasonal}The emote and its link are reviewed by hand.
        {:else if keeping}No listing review. You can ask for one later.
        {:else if instant}Instant approval: it’s listed on upload.
        {:else}Starts unlisted and goes to review.{/if}
        {#if instant && !seasonal}<a class="keep-link" href="/guidelines#listing" target="_blank" rel="noopener">What gets approved for listing<span class="sr-only"> (opens in a new tab)</span></a>{/if}
      </p>
    {#if room}
      <p class="ui-hint quota" class:full={room.full} role="status" id="quota-{uid}">
        {#if room.full}<span class="ui-error">{room.refusal}</span>{:else}{room.line}{/if}
      </p>
    {/if}
    </div>
    {#if permit}
      <!-- Not a flag but a link to another emote, so it stands last: its fields open into free room. -->
      <section class="seasonal" data-testid="seasonal-option" aria-label="Seasonal version">
        <div class="keep-row">
          <label class="keep-check" for="seasonal-{uid}">
            <input id="seasonal-{uid}" type="checkbox" data-testid="flag-seasonal" checked={seasonal} disabled={busy || !permit.allowed}
              aria-describedby={permitWhy ? `seasonal-why-${uid}` : `seasonal-tip-${uid}`} onchange={(e) => toggleSeasonal(e.currentTarget.checked)} />
            <strong>Seasonal version</strong>
          </label>
          <InfoTip label="Seasonal version" text="A Christmas, Halloween or other seasonal look of an emote that’s already on cyex.tv." id="seasonal-tip-{uid}" />
        </div>
        {#if permitWhy}
          <p class="ui-hint" id="seasonal-why-{uid}" data-testid="seasonal-refused">{permitWhy}</p>
        {:else if seasonal}
          <div class="extra">
            <div class="ui-field">
              <label class="ui-label" for="season-{uid}">Season</label>
              <select id="season-{uid}" class="ui-input" bind:value={seasonKey} disabled={busy}>
                {#each seasons as x (x.id)}<option value={x.key}>{x.name}</option>{/each}
              </select>
            </div>
            <EmotePicker bind:value={original} bind:query={originalQuery} label="Version of" placeholder="Name, ID, or link" disabled={busy} error={originalError} />
          </div>
        {/if}
      </section>
    {/if}
    </div>

    <div class="end">
      {#if forOther}
        <p class="whose" id="as-hint-{uid}" role="status" data-testid="upload-owner"><b><bdi>{clean(owner!.displayName)}</bdi></b>{logins?.of === otherId && logins?.text ? ` (${logins.text})` : ''} will own this emote, not you. It counts toward both of your hourly upload limits.</p>
        {#if loginsFailed}<RetryNote onretry={() => otherId && loadLogins(otherId)}>Couldn’t load this account’s login. Make sure it’s the right account before you upload.</RetryNote>{/if}
      {/if}
      <label class="accept" class:flash onanimationend={() => (flash = false)}>
        <input type="checkbox" bind:this={acceptBox} bind:checked={accepted} disabled={busy} data-testid="accept-rules"
          aria-invalid={tried && !accepted && picked ? 'true' : undefined} />
        <span>I accept the <a href="/guidelines" target="_blank" rel="noopener">rules and guidelines</a><span class="sr-only"> (opens in a new tab)</span></span>
      </label>
      {#if refusals && !accepted}{#key refusals}<p class="sr-only" role="alert">Accept the rules and guidelines to upload.</p>{/key}{/if}
      {#if lookalikes}
        <div class="like" role="alert" data-testid="looks-like">
          <p class="like-h">Looks like an existing emote</p>
          {@render likeList(lookalikes)}
          <button type="button" class="ui-btn secondary small" disabled={busy} onclick={() => send(true)}>Upload anyway</button>
        </div>
      {/if}
      {#if error}<p class="ui-error note" role="alert">{error}</p>{/if}
      {#if sameAs.length}{@render likeList(sameAs)}{/if}
      <div class="actions">
        {#if busy}
          <button type="button" class="ui-btn ghost" onclick={cancel}>Cancel</button>
        {:else}
          {#if dirty}
            <Confirm label="Discard" confirm="Click again: the image and fields are cleared" tone="plain" wide onconfirm={discard}>
              {#snippet trigger(props)}<button type="button" class="ui-btn ghost" {...props}>Discard</button>{/snippet}
            </Confirm>
          {:else}
            <button type="button" class="ui-btn ghost" onclick={discard}>Discard</button>
          {/if}
        {/if}
        <button class="ui-btn primary" type="submit" disabled={busy || !!room?.full} aria-describedby={room ? `quota-${uid}` : undefined}>
          {#if busy}<span class="ui-spinner small" aria-hidden="true"></span> Uploading…{:else}Upload{/if}
        </button>
      </div>
    </div>

  <div class="side">
    <div
      class="drop"
      class:over
      class:has={!!picked}
      class:invalid={(tried && !picked) || !!fileError}
      role="presentation"
      ondragover={(e) => { e.preventDefault(); over = true; }}
      ondragleave={() => (over = false)}
      ondrop={drop}
    >
      {#if picked}
        <div class="pv">
          {#if picked.unseen && !fileError}
            <p class="ui-hint">This browser can’t preview AVIF. It’s checked when you upload.</p>
          {:else if picked.width && !fileError}
            <LocalPreview src={picked.url} width={picked.width} height={picked.height} name={name.trim() || picked.file.name} />
          {:else if fileError}
            <p class="ui-error" role="alert">{fileError} {onedit ? 'Open it in the editor to fix it, or pick another file.' : 'Pick another image.'}</p>
          {:else}
            <p class="ui-hint">Reading image…</p>
          {/if}
        </div>
        <p class="meta ui-mono" title={picked.file.name}><bdi>{picked.file.name}</bdi> · {bytes(picked.file.size)}{#if picked.width}{' · '}{picked.width} × {picked.height}{/if}</p>
        {#if busy}
          <span class="sending"><span class="bar" role="progressbar" aria-label="Uploading {name}" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(progress * 100)}><span style:transform="scaleX({Math.max(0.04, progress)})"></span></span></span>
        {:else}
          <div class="ui-actions pick">
            {#if onedit}
              <button type="button" class="ui-btn small {fileError ? 'primary' : 'secondary'}" onclick={() => picked && onedit(picked.file)} data-testid="open-in-editor">Open in editor</button>
            {/if}
            <button type="button" class="ui-btn secondary small" bind:this={browse} onclick={() => input.click()}>Replace image</button>
          </div>
        {/if}
        {#if picked.height > 0 && picked.height < MIN_EMOTE_HEIGHT && !fileError}
          <p class="ui-hint" role="status" data-testid="small-note">This picture is only {picked.height} px tall. Emotes are shown from {MIN_EMOTE_HEIGHT} px, so it will look soft. You can still upload it.</p>
        {/if}
        {#if seasonal && original && picked.width && !fileError}
          <div class="compare" role="group" aria-label="How it shows in chat" data-testid="seasonal-compare">
            <figure>
              <span class="cmp-art">{#if ready(original)}<EmotePicture emote={original} shown={48} eager />{/if}</span>
              <figcaption><b><bdi>{clean(original.name)}</bdi></b>Original</figcaption>
            </figure>
            <Icon name="arrow-right" size={16} />
            <figure>
              <span class="cmp-art"><img src={picked.url} alt="This upload" /></span>
              <figcaption><b><bdi>{clean(original.name)}</bdi></b>{seasonName}</figcaption>
            </figure>
          </div>
          <p class="ui-hint cmp-note">Once approved, it’s listed as the {seasonName} version of <bdi>{clean(original.name)}</bdi>.</p>
        {/if}
        {#if picked.same.length}
          {@const line = sameFileLine(picked.same)}
          <p class="same" role="status">
            Looks like <a href="/emotes/{encodeURIComponent(picked.same[0].id)}" target="_blank" rel="noopener"><bdi>{clean(picked.same[0].name)}</bdi><span class="sr-only"> (opens in a new tab)</span></a>{#if line.by}{' '}<bdi>{clean(line.by)}</bdi>{/if}{line.more}, already on cyex.tv. You can add that one to your sets.
          </p>
        {/if}
      {:else}
        <Icon name="upload" size={28} />
        <p class="lead" class:missing={tried}>{tried ? 'Pick an image to upload.' : 'Drop an image here'}</p>
        <button type="button" class="ui-btn secondary" bind:this={browse} onclick={() => input.click()} aria-describedby="limits-{uid}">Browse files</button>
      {/if}
      {#if note}<p class="ui-hint">{note}</p>{/if}
    </div>
    <input bind:this={input} class="sr-only" type="file" tabindex="-1" accept={onedit ? `${UPLOAD_ACCEPT},${EDITOR_EXTRA}` : UPLOAD_ACCEPT}
      onchange={(e) => { add(e.currentTarget.files); e.currentTarget.value = ''; }} />
    <ul class="limits" id="limits-{uid}" aria-label="Limits">
      {#each uploadLimits(quota ? caps : null) as l (l)}<li>{l}</li>{/each}
    </ul>
  </div>
</form>

{#snippet likeList(list: SimilarEmote[])}
  <ul class="like-list" aria-label="Existing emotes it looks like">
    {#each list as m (m.id)}
      <li>
        <a href="/emotes/{encodeURIComponent(m.id)}" target="_blank" rel="noopener">
          <span class="like-pic"><Thumb emote={m} name="" box={32} /></span>
          <span class="like-name"><b><bdi>{clean(m.name)}</bdi></b>{#if m.owner}<span> by <bdi>{clean(m.owner)}</bdi></span>{/if}</span>
          <span class="like-pct ui-mono">{m.similarity}%</span>
          <span class="sr-only"> (opens in a new tab)</span>
        </a>
      </li>
    {/each}
  </ul>
{/snippet}

<style>
  /* Two columns: the form left, the drop zone right (its limits under it). From 760px down one column,
     the drop zone first and the actions pinned to the bottom of the sheet. */
  .up { display: grid; grid-template-columns: minmax(0, 340px) minmax(0, 1fr); height: 100%; min-height: 0; }
  /* The fields scroll; the rules box and the buttons stay at the bottom of the left column. */
  .up { grid-template-rows: minmax(0, 1fr) auto; }
  .fields { grid-column: 1; grid-row: 1; display: flex; flex-direction: column; gap: 12px; min-width: 0; min-height: 0; padding: 16px 20px 12px;
    overflow: hidden auto; overscroll-behavior: contain; border-right: 1px solid var(--border); }
  .end { grid-column: 1; grid-row: 2; border-right: 1px solid var(--border); }
  .side { grid-column: 2; grid-row: 1 / span 2; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto; gap: 12px; min-width: 0; min-height: 0; padding: 20px; overflow: hidden auto; }
  .as .ui-input { max-width: none; }
  .as-pick { position: relative; }
  .as-pick.mine .ui-input { padding-left: 30px; }
  .mine-mark { position: absolute; left: 10px; top: 50%; transform: translateY(-50%); display: inline-flex; color: var(--accent-text); pointer-events: none; }
  .mine-tip { position: absolute; left: -4px; bottom: calc(100% + 8px); z-index: var(--z-tip); padding: 5px 8px; border-radius: var(--radius-btn);
    background: var(--text); color: var(--bg); font-size: var(--t-fine); font-weight: 500; line-height: 1.2; white-space: nowrap;
    pointer-events: none; opacity: 0; transition: opacity var(--dur-pop) ease-out; }
  @media (hover: hover) { .as-pick.mine:hover .mine-tip, .as-pick.mine:has(select:focus-visible) .mine-tip { opacity: 1; transition-delay: var(--delay-tip); } }
  @media (forced-colors: active) { .mine-mark { color: Highlight; } }
  .up .ui-field { gap: 6px; }
  /* The name's hint and its errors stand beside the label, so neither adds a line. */
  .named { grid-template-columns: auto minmax(0, 1fr); align-items: baseline; column-gap: 12px; }
  .named .ui-input { grid-column: 1 / -1; grid-row: 2; }
  .named > :global(:nth-child(3)) { grid-column: 2; grid-row: 1; margin: 0; text-align: right; font-size: var(--t-fine); }
  .options { display: grid; }
  .head { display: inline-flex; align-items: center; gap: 2px; height: 1lh; }
  /* Room for its text and the link under it, so a tick above never moves what follows. */
  .review-note { margin: 0; }
  .review-note.two { min-height: 2lh; }
  .keep-row { display: flex; align-items: center; gap: 4px; }
  .keep-row.apart { margin-top: 6px; padding-top: 6px; border-top: 1px solid var(--border); }
  .keep-check { display: flex; align-items: center; gap: 10px; min-height: 30px; cursor: pointer; }
  .keep-check input { flex: none; width: 16px; height: 16px; margin: 0; accent-color: var(--primary); cursor: inherit; }
  .keep-check input:disabled { cursor: default; }
  .keep-check strong { font-size: var(--t-small); font-weight: 600; color: var(--text); }
  .keep-check:has(input:disabled) strong { color: var(--muted); }
  .keep-link { display: block; width: fit-content; color: var(--accent-text, var(--accent)); text-decoration: underline; text-underline-offset: 2px; }
  .seasonal { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; padding-top: 6px; border-top: 1px solid var(--border); }
  .seasonal p { margin: 0; }
  .seasonal .extra { display: grid; grid-template-columns: 124px minmax(0, 1fr); align-items: start; gap: 10px; }
  .compare { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 6px; width: min(320px, 100%); padding: 10px;
    border: 1px solid var(--border); border-radius: var(--radius-card); }
  .compare figure { margin: 0; display: grid; justify-items: center; gap: 4px; min-width: 0; font-size: var(--t-fine); color: var(--muted); }
  .compare figcaption { display: grid; justify-items: center; min-width: 0; max-width: 100%; }
  .compare figcaption b { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); font-weight: 600; }
  .cmp-art { display: grid; place-items: center; height: 48px; }
  .cmp-art :global(img), .cmp-art img { display: block; height: 48px; width: auto; max-width: 96px; object-fit: contain; }
  .compare > :global(.icon) { color: var(--dim); }
  .cmp-note { max-width: 40ch; }
  .quota { margin: 0; font-variant-numeric: tabular-nums; }
  .foot { display: grid; gap: 2px; }
  .end { display: grid; gap: 8px; padding: 8px 20px 16px; border-top: 1px solid var(--border); background: var(--elevated); }
  .whose { margin: 0; font-size: var(--t-small); line-height: 1.45; color: var(--text); overflow-wrap: anywhere; }
  .accept { display: flex; align-items: center; gap: 10px; min-height: 32px; font-size: var(--t-small); font-weight: 500; color: var(--text); cursor: pointer; }
  .accept input { flex: none; width: 16px; height: 16px; margin: 0; accent-color: var(--primary); }
  .accept.flash, .accept.flash a { animation: accept-flash .5s ease-out; }
  .accept.flash input { animation: accept-box .5s ease-out; }
  @keyframes accept-flash { 15%, 55% { color: var(--red); } }
  @keyframes accept-box { 15%, 55% { outline: 2px solid var(--red); outline-offset: 1px; accent-color: var(--red); } }
  .accept a { color: var(--accent-text, var(--accent)); text-decoration: underline; text-underline-offset: 2px; }
  .note { margin: 0; }
  .actions { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 8px; }
  .actions .ui-btn { min-height: var(--ctl-h); }

  /* The drop zone: a dashed hairline area, no card; it fills the column. */
  .drop { min-width: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; min-height: 320px; padding: 24px;
    border: 1px dashed var(--border-strong); border-radius: var(--radius-card); color: var(--muted); text-align: center;
    transition: border-color var(--fast), background-color var(--fast), color var(--fast); }
  .drop :global(svg) { color: var(--dim); }
  .drop.over { border-color: var(--accent-border); background: var(--surface-hover); color: var(--text); }
  .drop.invalid { border-color: var(--red); }
  .drop.has { justify-content: center; }
  .lead { margin: 0; font-size: var(--t-ui, 14px); font-weight: 600; color: var(--text); }
  .lead.missing { color: var(--red); }
  .drop p { margin: 0; }
  .pv { display: grid; place-items: center; max-width: 100%; min-height: 160px; }
  .pv :global(.sizes) { justify-content: center; }
  .meta { min-width: 0; max-width: 100%; font-size: var(--t-fine); color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .same { max-width: 52ch; font-size: var(--t-fine); line-height: 1.45; color: var(--muted); overflow-wrap: anywhere; }
  .same a { color: var(--accent-text); font-weight: 600; text-decoration: underline; text-underline-offset: 2px; }
  .like { display: grid; gap: 8px; padding: 10px 12px; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface); }
  .like-h { margin: 0; font-size: var(--t-small); font-weight: 600; color: var(--text); }
  .like .small { justify-self: start; }
  .like-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
  .like-list a { display: grid; grid-template-columns: 32px minmax(0, 1fr) auto; align-items: center; gap: 8px; min-height: 36px; color: var(--text); text-decoration: none; }
  .like-list a:hover .like-name b { text-decoration: underline; text-underline-offset: 2px; }
  .like-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .like-name b { color: var(--text); font-weight: 600; }
  .like-pct { font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .bar { display: block; width: min(240px, 100%); height: 3px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--primary); transform-origin: 0 50%; transition: transform var(--fast) linear; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .bar span { transition: none; } }
  .ui-btn.small { min-height: 32px; height: 32px; padding: 0 12px; }
  /* The progress bar stands where the buttons were, at their height. */
  .sending { display: grid; align-items: center; justify-items: center; width: 100%; height: 32px; }
  .actions .ghost { min-width: 92px; }
  .pick { justify-content: center; }
  .limits { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; justify-content: center; gap: 4px 16px;
    font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .limits li { white-space: nowrap; }
  .ui-spinner.small { flex: none; width: 13px; height: 13px; border-color: color-mix(in srgb, var(--primary-ink) 35%, transparent); border-top-color: var(--primary-ink); }

  @media (max-width: 719.98px) {
    .up { display: flex; flex-direction: column; overflow: hidden auto; overscroll-behavior: contain; }
    .side { order: 1; flex: none; grid-template-rows: auto auto; overflow: visible; padding-bottom: 8px; }
    .fields { order: 2; flex: none; overflow: visible; padding-top: 4px; border-right: 0; }
    .end { order: 3; position: sticky; bottom: 0; z-index: 2; margin-top: auto; border-right: 0; padding-bottom: calc(12px + env(safe-area-inset-bottom, 0px)); }
    /* One height empty and filled, so a pick moves none of the form; extras scroll inside. */
    .drop, .drop.has { flex: none; height: 340px; min-height: 0; justify-content: safe center; overflow: hidden auto; }
    .drop > :global(*) { flex: none; }
    .pv { width: 100%; }
    .pv :global(.sizes) { flex-wrap: nowrap; justify-content: safe center; width: 100%; overflow-x: auto; }
    .pv :global(.sizes li) { flex: none; }
  }
  /* Phones: 16px fields, 44px targets. */
  @media ((hover: none) and (pointer: coarse)), (max-width: 639.98px) {
    .ui-btn.small, .actions .ui-btn { min-height: 44px; height: 44px; }
    .accept, .keep-check { min-height: 44px; }
    .sending { height: 44px; }
  }
  @media (hover: hover) { .drop:not(.has):hover { border-color: var(--accent-border); } }
</style>
