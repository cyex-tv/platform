<script lang="ts">
  import '../app.css';
  import ArtPicker from '$lib/art/ArtPicker.svelte';
  import { art } from '$lib/art/style.svelte';
  import AmbientField from '$lib/shell/AmbientField.svelte';
  import { untrack, type Component } from 'svelte';
  import { goto } from '$app/navigation';
  import { navigating, page } from '$app/state';
  import Footer from '$lib/components/Footer.svelte';
  import Meta from '$lib/components/Meta.svelte';
  import { preconnectOrigins } from '$lib/api';
  import { siteMeta, type Meta as PageMeta } from '$lib/meta';
  import AnnouncementBar from '$lib/shell/AnnouncementBar.svelte';
  import AppHeader from '$lib/shell/AppHeader.svelte';
  import StaffMessageBar from '$lib/shell/StaffMessageBar.svelte';
  import { staffMessages } from '$lib/shell/staff-messages.svelte';
  import { asksForSheet, shortcuts } from '$lib/shell/shortcuts.svelte';
  import { titleTruncated } from '$lib/shell/truncated';
  import Toasts from '$lib/tool/Toasts.svelte';
  import { syncMotion } from '$lib/shell/motion.svelte';
  import { syncPauseEmotes } from '$lib/shell/pause-emotes.svelte';
  import { watchDpr } from '$lib/dpr.svelte';
  import { watchInput } from '$lib/shell/input';
  import { startAvif } from '$lib/avif-support';
  import { installDialogRules } from '$lib/shell/dialogs';
  import { installKeepFocus } from '$lib/shell/keep-focus';
  import { keepCosmeticsFresh } from '$lib/cosmetics/store.svelte';
  import SignInDialog from '$lib/shell/SignInDialog.svelte';
  import { bugReport } from '$lib/shell/bug-report.svelte';
  import { openSignIn, signInBack } from '$lib/shell/signin.svelte';
  import { loadMe, session } from '$lib/tool/session.svelte';
  import { offerConsoleToken } from '$lib/account/console-token';
  import { whatsNew } from '$lib/changelog/seen.svelte';
  import { openUpload, upload, opensDialog, uploadFor, uploadParam, withoutUploadParam } from '$lib/upload/upload.svelte';
  import { importFlow } from '$lib/import/import.svelte';
  import { emoteNames } from '$lib/sets/names.svelte';
  import { countVisit } from '$lib/shell/visit';

  let { children } = $props();
  // One shell for every route: AppHeader, main, Footer (left out where a page's data says `footer: 'none'`). Pages (and the signed-in group's layout)
  // only fill main, with RailLayout or ColumnLayout. A page's load may return `footer: 'slim'`
  // (the docs) to end the page without the gap above the footer.

  // Only the browser has the session cookie; signed out is the default. The signed-in layout
  // asks too (to send you to sign in), and loadMe() shares one request between the two.
  // The reduced-motion setting, for the pictures that choose a still by it.
  $effect(syncMotion);
  // `?art=`: compare the looks of the 3D objects (art/style.svelte.ts).
  $effect(() => untrack(() => art.start()));
  $effect(syncPauseEmotes);
  // The screen's pixel ratio, for the pictures that pick their file in script (no srcset).
  $effect(watchDpr);
  $effect(watchInput);
  // Whether still pictures can come as AVIF (checked once; see avif-support.ts).
  $effect(startAvif);
  // Every pop-up: holds its size, closes on a click outside, locks the page behind.
  $effect(installDialogRules);
  // A submit button that goes disabled while it sends keeps the keyboard's place.
  $effect(installKeepFocus);
  // Badges and paints staff change while the page is open show in their new version.
  $effect(keepCosmeticsFresh);
  // Whether this device has seen the newest changelog entry (the account menu's dot).
  $effect(() => whatsNew.load(page.data.latestChange ?? ''));
  $effect(() => {
    loadMe().catch(() => {});
  });
  // The anonymous daily visitor count (ADR 0072): one cookie-less beacon per page load.
  $effect(() => countVisit());
  // Whether this device is signed in, for app.html's first-paint hint (data-signed on <html>).
  $effect(() => {
    if (!session.known) return;
    const on = !!session.me && !session.ended;
    document.documentElement.toggleAttribute('data-signed', on);
    try {
      localStorage.setItem('cyexSigned', on ? '1' : '0');
      if (on) localStorage.setItem('cyexMe', session.me!.id);
      else localStorage.removeItem('cyexMe');
    } catch {
      /* no hint next time */
    }
  });

  // Signed in, `copy(await cyextv.token())` in the console gives a personal API token (ADR 0028);
  // the session cookie itself stays out of reach of scripts.
  $effect(() => {
    if (session.known) offerConsoleToken(!!session.me && !session.ended);
  });

  // The own-profile hint (app.html) only holds for the first paint: once the session is known,
  // the profile renders its own buttons, so the hint goes.
  $effect(() => {
    if (session.known) document.documentElement.removeAttribute('data-own');
  });

  // There is no upload page: every old link to /me/upload or /upload (an empty "Your emotes", the
  // editors' Upload for an account) opens the upload dialog over the current page instead, with
  // its `?for=`. Signed out, or Ctrl/⌘-click, the link goes to the server, which sends you back
  // with `?upload` (below).
  function uploadLinks(e: MouseEvent) {
    if (!session.me) return;
    const link = (e.target as Element | null)?.closest?.('a[href]');
    if (!(link instanceof HTMLAnchorElement)) return;
    const here = new URL(location.href);
    if (!opensDialog(e, link, here)) return;
    e.preventDefault();
    openUpload(uploadFor(link.href, here));
  }
  // `?upload` (from the /me/upload and /upload redirects): signed in, the dialog opens and the
  // address loses it; signed out, sign in first and come back here.
  $effect(() => {
    const asked = uploadParam(page.url);
    if (!asked || !session.known) return;
    const clean = withoutUploadParam(page.url);
    untrack(() => {
      if (session.me) {
        openUpload(asked.for);
        void goto(clean, { replaceState: true, noScroll: true, keepFocus: true });
      } else {
        void goto(`/signin?back=${encodeURIComponent(page.url.pathname + page.url.search)}`, { replaceState: true });
      }
    });
  });
  // Every link to /signin opens the sign-in pop-up over this page instead (lib/shell/signin.svelte.ts).
  // Ctrl/⌘-click or a new tab still goes to the page.
  function signInLinks(e: MouseEvent) {
    if (session.me && !session.ended) return;
    const link = (e.target as Element | null)?.closest?.('a[href]');
    if (!(link instanceof HTMLAnchorElement)) return;
    const back = signInBack(e, link, new URL(location.href));
    if (back === null) return;
    e.preventDefault();
    openSignIn(back);
  }
  // Capture, so these run before the router's own click handler (which skips prevented clicks).
  $effect(() => {
    document.addEventListener('click', uploadLinks, true);
    document.addEventListener('click', signInLinks, true);
    return () => {
      document.removeEventListener('click', uploadLinks, true);
      document.removeEventListener('click', signInLinks, true);
    };
  });

  // The upload dialog and the shortcut sheet are built on first use (the Upload button, `?upload`,
  // an upload link; `?` or the footer's link), not shipped with every page. Once built they stay,
  // so what you picked to upload is still there when the dialog opens again.
  let UploadDialog = $state.raw<Component | null>(null);
  let ShortcutSheet = $state.raw<Component | null>(null);
  $effect(() => {
    if (session.me && upload.open && !UploadDialog) void import('$lib/upload/UploadDialog.svelte').then((m) => (UploadDialog = m.default));
  });
  // The bug report dialog (ADR 0062), built the first time "Report a bug" is used.
  let BugReportDialog = $state.raw<Component | null>(null);
  $effect(() => {
    if (session.me && bugReport.open && !BugReportDialog) void import('$lib/shell/BugReportDialog.svelte').then((m) => (BugReportDialog = m.default));
  });
  // Messages staff wrote to you (ADR 0123): asked once the account is known. Their pop-ups come before
  // every other automatic one, so those are built only once there is none left to show.
  $effect(() => {
    if (!session.known) return;
    const id = session.me && !session.ended ? session.me.id : null;
    untrack(() => staffMessages.follow(id));
  });
  $effect(() => staffMessages.watch());
  const staffAsked = $derived(session.known && (!session.me || session.ended || (staffMessages.account === session.me.id && staffMessages.settled)));
  const staffClear = $derived(staffAsked && !staffMessages.popups.length);
  const who = $derived(session.me?.id ?? '');
  /** Whose turn it is for the other pop-ups; once given it stays, so a later message closes none. */
  let turnFor = $state<string | null>(null);
  let staffShowed = false;
  $effect(() => {
    if (!staffClear) {
      if (staffMessages.popups.length) staffShowed = true;
      return;
    }
    const w = who;
    // After a staff pop-up, its exit gets a moment first.
    const t = setTimeout(() => (turnFor = w), staffShowed ? 450 : 0);
    return () => clearTimeout(t);
  });
  const turn = $derived(turnFor === who);
  let StaffMessageDialog = $state.raw<Component | null>(null);
  $effect(() => {
    if (session.me && (staffMessages.popups.length || staffMessages.reading) && !StaffMessageDialog) void import('$lib/shell/StaffMessageDialog.svelte').then((m) => (StaffMessageDialog = m.default));
  });
  // A held place for the banner, only where no announcement holds one already.
  const staffHold = $derived(!!page.data.staffHold && !staffAsked && !page.data.announcement);
  // The emote import (ADR 0043): the sign-up prompt asks once per page load whether to show itself
  // (signed in, not on the sign-in pages); the import dialog is built when it first opens.
  let ImportPrompt = $state.raw<Component | null>(null);
  let ImportDialog = $state.raw<Component | null>(null);
  const prompting = $derived(!!session.me && !session.ended && !/^\/(signin|authorize|restore)(\/|$)/.test(page.url.pathname));
  $effect(() => {
    if (prompting && !ImportPrompt) void import('$lib/import/ImportPrompt.svelte').then((m) => (ImportPrompt = m.default));
  });
  // A campaign's free-trial pop-up (ADR 0056): built for signed-in pages, it reads the offers once per page load.
  let CampaignPopup = $state.raw<Component | null>(null);
  $effect(() => {
    if (prompting && !CampaignPopup) void import('$lib/campaigns/CampaignPopup.svelte').then((m) => (CampaignPopup = m.default));
  });
  // Staff's pop-up announcements: for everyone, signed in or not, off the sign-in pages; waits for any open dialog.
  let AnnouncementPopup = $state.raw<Component | null>(null);
  const popupOk = $derived(!/^\/(signin|authorize|activate|restore|redeem)(\/|$)/.test(page.url.pathname));
  $effect(() => {
    if (popupOk && !AnnouncementPopup) void import('$lib/shell/AnnouncementPopup.svelte').then((m) => (AnnouncementPopup = m.default));
  });
  $effect(() => {
    if (session.me && importFlow.open && !ImportDialog) void import('$lib/import/ImportDialog.svelte').then((m) => (ImportDialog = m.default));
  });
  // "Add as…" (an emote under a name of your own in a set), built the first time it is used.
  let EmoteNamesDialog = $state.raw<Component | null>(null);
  $effect(() => {
    if (session.me && emoteNames.request && !EmoteNamesDialog) void import('$lib/sets/EmoteNamesDialog.svelte').then((m) => (EmoteNamesDialog = m.default));
  });
  $effect(() => {
    if (shortcuts.open && !ShortcutSheet) void import('$lib/shell/ShortcutSheet.svelte').then((m) => (ShortcutSheet = m.default));
  });
  // `?` before the sheet exists: open it (it shows as soon as it is built); after, the sheet's own key handling runs.
  function sheetKey(e: KeyboardEvent) {
    if (ShortcutSheet || !asksForSheet(e) || document.querySelector('dialog[open]')) return;
    e.preventDefault();
    shortcuts.open = !shortcuts.open;
  }

  // A thin bar under the nav while a page loads: it shows only after a short delay, crawls to
  // 85%, then fills and fades when the page arrives.
  let bar = $state<'idle' | 'run' | 'done'>('idle');
  $effect(() => {
    const going = !!navigating.to;
    const now = untrack(() => bar);
    if (going) {
      if (now !== 'done') {
        bar = 'run';
        return;
      }
      // Still fading from the last load: start again from empty, not backwards from full.
      bar = 'idle';
      const f = requestAnimationFrame(() => requestAnimationFrame(() => (bar = 'run')));
      return () => cancelAnimationFrame(f);
    }
    if (now !== 'run') return;
    bar = 'done';
    const t = setTimeout(() => (bar = 'idle'), 400);
    return () => clearTimeout(t);
  });
</script>

<svelte:document onpointerover={titleTruncated} />
<svelte:window onkeydown={sheetKey} />

<svelte:head>
  <!-- The API and the picture CDN: their connections open while the page loads, not at its first request. -->
  {#each preconnectOrigins() as origin (origin)}<link rel="preconnect" href={origin} />{/each}
</svelte:head>

<!-- Link previews: the page's own card (from its load) or the site's. -->
<!-- A page whose load sets `meta: null` (the redeem page) has no link preview at all. -->
{#if page.data.meta !== null}<Meta meta={(page.data.meta as PageMeta | undefined) ?? siteMeta(page.url.pathname)} />{/if}

{#if /^\/(?:search|emotes|users|shop|me\/(?:settings|subscription))(?:\/|$)/.test(page.url.pathname)}
  <AmbientField />
{/if}
<a class="skip" href="#main">Skip to content</a>
{#if page.data.skipTo}<a class="skip" href="#{page.data.skipTo}">Skip to contents</a>{/if}
<AppHeader />
<!-- One bar: a staff message first, the site's announcement once that is closed. -->
{#if staffHold}
  <StaffMessageBar hold />
{:else if staffMessages.banner}
  <StaffMessageBar />
{:else}
  <AnnouncementBar />
{/if}
<div class="progress {bar}" aria-hidden="true"></div>
<main id="main" tabindex="-1">
  {@render children()}
</main>
{#if page.data.footer !== 'none'}<Footer slim={page.data.footer === 'slim'} />{/if}
<Toasts />
{#if ShortcutSheet}<ShortcutSheet />{/if}
{#if session.me && UploadDialog}<UploadDialog />{/if}
{#if session.me && BugReportDialog}<BugReportDialog />{/if}
{#if session.me && ImportDialog}<ImportDialog />{/if}
{#if session.me && EmoteNamesDialog}<EmoteNamesDialog />{/if}
{#if session.me && StaffMessageDialog}<StaffMessageDialog />{/if}
{#if ImportPrompt && turn}<ImportPrompt path={page.url.pathname} />{/if}
{#if CampaignPopup && session.me && turn}<CampaignPopup path={page.url.pathname} />{/if}
{#if AnnouncementPopup && popupOk && turn}<AnnouncementPopup />{/if}
<SignInDialog />
<ArtPicker />

<style>
  main:focus { outline: none; }
  /* While something on the page is still loading (a loading state, a grid fetching), the footer waits, hidden
     but in place: a page growing under a visible footer would shove it down. */
  :global(main:has([aria-busy='true']:not(dialog *)) + .footer) { visibility: hidden; }
  .progress { position: fixed; top: calc(var(--top-h) + 1px + env(safe-area-inset-top, 0px)); left: 0; right: 0; height: 2px;
    z-index: var(--z-nav); pointer-events: none; background: var(--primary); transform-origin: 0 50%;
    opacity: 0; transform: scaleX(0); }
  .progress.run { opacity: 1; transform: scaleX(.85);
    transition: opacity var(--fast) ease-out var(--delay-progress), transform var(--dur-progress) linear var(--delay-progress); }
  .progress.done { opacity: 0; transform: scaleX(1);
    transition: transform var(--fast) ease-out, opacity var(--fast) ease-out var(--fast); }
  /* Reduced motion: no crawl and no static full-width bar; the bar stays hidden. */
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .progress { display: none; } }
  :global(html[data-motion='reduce']) .progress { display: none; }
  @media (forced-colors: active) { .progress { background: Highlight; } }
</style>
