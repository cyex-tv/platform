// cyex docs behaviour, as the cyex logs API docs behave (the logs frontend's Docs.svelte scroll-spy
// and DocsSidebar), typed and framework-free: scroll-spy, an index that follows the reader both
// ways, independent column scrolling, the Ctrl/Cmd+K filter and shared code-sample tabs. Call it
// from an $effect once the sections have rendered and return the cleanup it gives back.
//
// Changes for the site shell: the sticky header is the site's own (.app-header), so the spy's offset is
// its height + 18 (the logs docs: a 62px header and 80px); the Ctrl/Cmd+K listener runs on window in
// the capture phase and stops there, so the shortcut reaches the filter, not the command palette.
//
// Additions for /developers:
// - # links. An index entry or a heading's # link scrolls to its section and writes the address
//   with replaceState (`setHash`), so a copied address lands on that section.
// - Drawn-later groups. A container [data-lazy=id] holds sized stubs (section.stub[id]) until
//   `load(id)` draws it: when it comes within two screens, or at once when a link, the address
//   or an index entry points into it. After a draw (the `docs:drawn` event) the page is measured
//   again and a pending jump lands on its section.
//
// Markup it expects (see the cyex-docs starter page):
//   .app-header                                 the site's sticky header
//   aside.docs-nav > .nav-search > input        the filter
//   aside.docs-nav nav.nav-scroll               the index; its own scroll container
//     .nav-group > .nav-group-title + a.nav-item[href="#id"]
//   section[id]                                 one per index entry, in the same order

import { stillNow } from '$lib/media.svelte';

export interface DocsOptions {
  headerOffset?: number; // default: the nav's height + 18
  band?: [number, number];
  park?: number;
  langKey?: string;
  /** false: the page filters its own index and body (/help); the filter block is left out. */
  filter?: boolean;
  /** Draws a drawn-later group ([data-lazy=id]). */
  load?: (groupId: string) => Promise<void>;
  /** Writes `#id` into the address without a history entry (default: history.replaceState). */
  setHash?: (hash: string) => void;
}

export function initDocs(root: ParentNode = document, opts: DocsOptions = {}): () => void {
  const BAND = opts.band ?? [0.25, 0.6]; // the comfortable zone, as fractions of the rail
  const PARK = opts.park ?? 0.35; // where an item is brought to when it leaves it
  const LANG_KEY = opts.langKey ?? 'cyexDocsLang';

  const header = document.querySelector<HTMLElement>('.app-header, .nav'); // the site's sticky header
  const headerOffset = () => opts.headerOffset ?? (header?.getBoundingClientRect().height ?? 62) + 18;
  const aside = root.querySelector<HTMLElement>('.docs-nav')!;
  const nav = root.querySelector<HTMLElement>('.nav-scroll')!;
  const toc = root.querySelector<HTMLDetailsElement>('details.nav-toc');
  const stacked = () => getComputedStyle(aside).position !== 'sticky';
  const search = root.querySelector<HTMLElement>('.nav-search');
  const input = search?.querySelector('input') ?? null;
  // Read when measuring: a drawn-later group's sections arrive after the page has started.
  const sections = () => [...root.querySelectorAll<HTMLElement>('section[id]')];
  const items = new Map([...nav.querySelectorAll<HTMLAnchorElement>('a.nav-item')].map((a) => [decodeURIComponent(a.getAttribute('href')!.slice(1)), a]));
  const reduced = stillNow;
  const cleanups: (() => void)[] = [];
  const on = <E extends Event>(target: EventTarget, type: string, fn: (e: E) => void, options?: AddEventListenerOptions) => {
    target.addEventListener(type, fn as EventListener, options);
    cleanups.push(() => target.removeEventListener(type, fn as EventListener, options));
  };
  const hashId = () => decodeURIComponent(location.hash.slice(1));

  // ---------- scroll-spy ----------
  // The active section is the last one whose top has passed under the sticky header. Offsets are
  // measured once (and again on resize) and compared with scrollY: an IntersectionObserver band thin
  // enough for one section is thin enough for two to straddle it, and then it lights the one you leave.
  let tops: { id: string; top: number }[] = [];
  // The first measurement forces layout of the whole (very long) page. Without a deep link to jump
  // to, it waits until the page has painted, so it isn't one more long task on top of hydrating.
  let deferFirst = !location.hash;
  let dirty = false;
  const measure = () => {
    if (deferFirst) {
      dirty = true;
      return;
    }
    tops = sections().map((s) => ({ id: s.id, top: s.getBoundingClientRect().top + scrollY }));
  };

  let activeId: string | null = null;
  let edge: 'top' | 'end' | null = null; // the page is at one of its ends
  let picked: string | null = null; // the entry last picked in the index, until the reader scrolls
  let frame = 0;

  function update() {
    frame = 0;
    if (dirty) {
      dirty = false;
      measure();
    }
    if (!tops.length) return;
    const atTop = scrollY <= 2;
    // At the very bottom the final section may be too short to ever reach the header.
    const atEnd = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
    // A picked one that can't get up to the header, because the page ends first, is still the one picked.
    const kept = atEnd ? tops.find((t) => t.id === picked) : undefined;
    let current = tops[0];
    if (kept) current = kept;
    else if (atEnd) current = tops[tops.length - 1];
    else {
      const y = scrollY + headerOffset();
      // Two pixels of slack: a hash jump parks a section exactly on the boundary.
      for (const t of tops) {
        if (t.top <= y + 2) current = t;
        else break;
      }
    }
    const nextEdge = atTop ? 'top' : atEnd && !kept ? 'end' : null;
    if (current.id !== activeId || nextEdge !== edge) {
      setActive(current.id);
      edge = nextEdge;
      follow();
    }
  }
  const onScroll = () => {
    if (!frame) frame = requestAnimationFrame(update);
  };
  // Layout changed (resize, fonts, a group drawn): measure again, once per frame.
  const onResize = () => {
    dirty = true;
    onScroll();
  };

  function setActive(id: string) {
    if (id === activeId) return;
    if (activeId) {
      items.get(activeId)?.classList.remove('active');
      items.get(activeId)?.removeAttribute('aria-current');
    }
    activeId = id;
    items.get(id)?.classList.add('active');
    items.get(id)?.setAttribute('aria-current', 'location');
  }

  // ---------- the rail follows, both ways ----------
  // The lit item (with its group's heading when it leads the group) is kept inside a band around
  // the middle of the rail, so the index travels with the reader going down exactly as it does
  // going up. At the page's top the rail goes to its top; at the page's end, to its end. A rail the
  // reader just scrolled by hand is left alone until the next change of section.
  let railTouchedAt = -Infinity;

  function follow() {
    if (stacked()) return; // stacked layout: the rail isn't beside the text
    if (performance.now() - railTouchedAt < 1200) return;
    const max = nav.scrollHeight - nav.clientHeight;
    if (max <= 0) return;

    let target: number;
    if (edge === 'top') target = 0;
    else if (edge === 'end') target = max;
    else {
      const el = activeId ? items.get(activeId) : undefined;
      if (!el || el.hidden) return;
      const group = el.closest('.nav-group');
      const leads = group && group.querySelector('.nav-item:not([hidden])') === el;
      const anchor = (leads && group.querySelector('.nav-group-title')) || el;
      const box = nav.getBoundingClientRect();
      const h = nav.clientHeight;
      const top = anchor.getBoundingClientRect().top - box.top;
      const bottom = el.getBoundingClientRect().bottom - box.top;
      if (top >= h * BAND[0] && bottom <= h * BAND[1]) return; // already comfortable
      target = nav.scrollTop + top - h * PARK;
    }
    target = Math.max(0, Math.min(max, Math.round(target)));
    if (Math.abs(target - nav.scrollTop) < 2) return;
    nav.scrollTo({ top: target, behavior: reduced() ? 'auto' : 'smooth' });
  }

  // ---------- drawn-later groups ----------
  // A jump into a group that is not drawn yet lands on its stub at once, and again on the real
  // section once the group is drawn, unless the reader has scrolled on their own since.
  let pending: string | null = null; // a jump in flight: checked once when the scroll ends
  let awaiting: string | null = null; // a jump into a group not drawn yet: landed again once it is
  const lazyOf = (id: string) => document.getElementById(id)?.closest<HTMLElement>('[data-lazy]')?.dataset.lazy;
  const draw = (id: string) => {
    const group = lazyOf(id);
    if (group && opts.load) void opts.load(group);
  };
  const land = (id: string) => document.getElementById(id)?.scrollIntoView({ behavior: 'instant', block: 'start' });
  // The way to a picked section. The browser's own smooth scroll aims at where the section was on
  // the click, but the ones passed take their real heights on the way (content-visibility), so it
  // went past and then jumped back. This one looks up the section on every frame: each step covers
  // its share of what is left to the place the section has now, and a change of height is spread
  // over the rest of the way.
  let gliding = 0;
  const stopGlide = () => {
    cancelAnimationFrame(gliding);
    gliding = 0;
  };
  cleanups.push(stopGlide);
  const ease = (p: number) => (p < 0.5 ? 4 * p ** 3 : 1 - (2 - 2 * p) ** 3 / 2);
  function glide(id: string) {
    stopGlide();
    const el = document.getElementById(id);
    if (!el || reduced()) return land(id);
    const room = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) || 0;
    const left = () => {
      const to = (document.getElementById(id)?.getBoundingClientRect().top ?? room) + scrollY - room;
      return Math.max(0, Math.min(to, document.documentElement.scrollHeight - innerHeight)) - scrollY;
    };
    const ms = Math.min(800, 300 + Math.abs(left()) / 12);
    const start = performance.now();
    let done = 0;
    const step = () => {
      const now = ease(Math.min(1, (performance.now() - start) / ms));
      if (now < 1) {
        scrollTo({ top: scrollY + (left() * (now - done)) / (1 - done), behavior: 'instant' });
        done = now;
        gliding = requestAnimationFrame(step);
        return;
      }
      gliding = 0;
      pending = null;
      land(id);
      // In a group not drawn yet, `docs:drawn` lands it; otherwise hold it while the last ones settle.
      if (!lazyOf(id)) {
        awaiting = id;
        settle(id);
      }
    };
    gliding = requestAnimationFrame(step);
  }
  const aim = (id: string) => {
    pending = id;
    awaiting = lazyOf(id) ? id : null;
  };
  const drop = () => {
    pending = awaiting = picked = null;
    stopGlide();
  };
  // The sections around a freshly drawn one take their real sizes over the next frames: keep the
  // target under the header until they have (half a second), unless the reader scrolls first.
  let settleFrame = 0;
  function settle(id: string) {
    const until = performance.now() + 500;
    cancelAnimationFrame(settleFrame);
    const step = () => {
      if (awaiting !== id) return;
      const el = document.getElementById(id);
      if (!gliding && el && Math.abs(el.getBoundingClientRect().top - headerOffset()) > 2) land(id);
      if (performance.now() < until) settleFrame = requestAnimationFrame(step);
      else awaiting = null;
    };
    step();
  }
  cleanups.push(() => cancelAnimationFrame(settleFrame));
  on(window, 'wheel', drop, { passive: true });
  on(window, 'touchmove', drop, { passive: true });
  on<KeyboardEvent>(window, 'keydown', (e) => {
    if (['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(e.key)) drop();
  });
  // The browser's own jump (an ordinary in-page link) across sections still being laid out can stop
  // short: finish it.
  on(window, 'scrollend', () => {
    if (gliding) return;
    const id = pending;
    pending = null;
    const el = id ? document.getElementById(id) : null;
    if (id && el && Math.abs(el.getBoundingClientRect().top - headerOffset()) > 2) land(id);
  });
  on<CustomEvent<{ id: string }>>(root, 'docs:drawn', (e) => {
    initLang();
    onResize();
    if (awaiting && (e.target as Element).contains(document.getElementById(awaiting))) settle(awaiting);
  });

  const lazy = [...root.querySelectorAll<HTMLElement>('[data-lazy]')];
  if (lazy.length && opts.load && typeof IntersectionObserver !== 'undefined') {
    // Two screens ahead (and behind), so a reader scrolling at an ordinary pace never meets a stub.
    const io = new IntersectionObserver(
      (entries) => {
        for (const en of entries)
          if (en.isIntersecting) {
            io.unobserve(en.target);
            const id = (en.target as HTMLElement).dataset.lazy;
            if (id) void opts.load!(id).then(() => (en.target as HTMLElement).dataset.lazy && io.observe(en.target)); // failed: watch again
          }
      },
      { rootMargin: '200% 0px' },
    );
    for (const el of lazy) io.observe(el);
    cleanups.push(() => io.disconnect());
  }

  // ---------- # links ----------
  // An index entry or a heading's # link: go there, and put it in the address without adding a
  // history entry. Other in-page links (a guide's "see …") are ordinary links; when they point
  // into a group that is not drawn yet, it is drawn.
  const setHash = opts.setHash ?? ((hash: string) => history.replaceState(history.state, '', hash));
  on<MouseEvent>(root, 'click', (e) => {
    const a = (e.target as Element).closest<HTMLAnchorElement>('a[href^="#"]');
    const href = a?.getAttribute('href');
    if (!a || !href || href.length < 2) return;
    const id = decodeURIComponent(href.slice(1));
    if (a.matches('a.nav-item')) railTouchedAt = -Infinity; // picking an entry is not a manual scroll of the rail
    if (!document.getElementById(id)) return;
    aim(id);
    draw(id);
    if (!a.matches('a.nav-item, a.hash-link') || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    setHash(`#${encodeURIComponent(id)}`);
    picked = id;
    glide(id);
    onScroll(); // with nothing left to scroll, the index still follows the pick
    a.blur();
  });
  // Back/forward and typed addresses: the browser has jumped to the stub; draw its group.
  const onHash = () => {
    const id = hashId();
    if (id && document.getElementById(id)) {
      aim(id);
      draw(id);
    }
  };
  on(window, 'hashchange', onHash);

  // ---------- two columns, two scrolls ----------
  // Whichever column the pointer is over is the one that moves. overscroll-behavior on the rail
  // stops it handing the wheel to the page at its ends; this covers the parts that aren't scroll
  // containers (search box, padding, a filtered-down short list).
  on<WheelEvent>(
    aside,
    'wheel',
    (e) => {
      if (stacked()) return;
      railTouchedAt = performance.now();
      if (!nav.contains(e.target as Node)) {
        e.preventDefault();
        return;
      }
      const atTop = nav.scrollTop <= 0;
      const atEnd = nav.scrollTop + nav.clientHeight >= nav.scrollHeight - 1;
      if ((e.deltaY < 0 && atTop) || (e.deltaY > 0 && atEnd)) e.preventDefault();
    },
    { passive: false },
  );
  on(nav, 'pointerdown', () => {
    railTouchedAt = performance.now();
  });
  on(nav, 'touchmove', () => {
    railTouchedAt = performance.now();
  }, { passive: true });

  // ---------- contents ----------
  // The other docs pages wrap their index in an always-open <details class="nav-toc">.
  if (toc) toc.open = true;

  // ---------- filter ----------
  if (search && input && opts.filter !== false) {
    const kbd = search.querySelector('.nav-kbd');
    if (kbd) kbd.textContent = /Mac|iP(hone|ad|od)/.test(navigator.platform || navigator.userAgent) ? '⌘K' : 'Ctrl K';
    const empty = nav.querySelector<HTMLElement>('.nav-empty');
    const status = nav.querySelector<HTMLElement>('[data-filter-status]');
    const apply = () => {
      const q = input.value.trim().toLowerCase();
      search.classList.toggle('has-value', !!input.value);
      let any = false;
      let total = 0;
      // Entries match on their own text (label, method, path); a group heading never matches by
      // itself, so "admin" finds admin endpoints by their own names. A group with none goes.
      for (const group of nav.querySelectorAll<HTMLElement>('.nav-group')) {
        let shown = 0;
        for (const a of group.querySelectorAll<HTMLElement>('.nav-item')) {
          const hit = !q || (a.textContent + ' ' + (a.dataset.search ?? '')).toLowerCase().includes(q);
          a.hidden = !hit;
          if (hit) shown++;
        }
        group.hidden = !shown;
        if (shown) any = true;
        total += shown;
      }
      // One short line for screen readers: how many entries match (nothing while no filter is on).
      if (status) status.textContent = q ? (total ? `${total} ${total === 1 ? 'entry matches' : 'entries match'}` : 'Nothing matches') : '';
      if (empty) {
        empty.hidden = any;
        empty.textContent = `Nothing matches "${input.value}".`;
      }
    };
    on(input, 'input', apply);
    const clear = search.querySelector('.input-clear');
    if (clear) {
      // It never takes focus itself, and leaves the cursor in the field (the logs ClearButton).
      on<MouseEvent>(clear, 'mousedown', (e) => e.preventDefault());
      on(clear, 'click', () => {
        input.value = '';
        apply();
        input.focus();
      });
    }
    on<KeyboardEvent>(
      window,
      'keydown',
      (e) => {
        if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === 'k') {
          e.preventDefault();
          e.stopPropagation(); // the site's command palette listens on window too
          input.focus();
          input.select();
        } else if (e.key === 'Escape' && document.activeElement === input) {
          input.value = '';
          apply();
          input.blur();
        }
      },
      { capture: true },
    );
  }

  // ---------- code samples ----------
  // One language choice for the whole page, remembered: picking Python once shouldn't mean
  // picking it again on the next endpoint.
  const setLang = (lang: string) => {
    for (const tab of root.querySelectorAll<HTMLElement>('.lang-tab')) {
      const sel = tab.dataset.lang === lang;
      tab.setAttribute('aria-selected', String(sel));
      tab.classList.toggle('active', sel);
      tab.tabIndex = sel ? 0 : -1; // roving: one tab stop per tablist
    }
    for (const pre of root.querySelectorAll<HTMLElement>('pre[data-lang]')) pre.hidden = pre.dataset.lang !== lang;
  };
  let lang: string | undefined;
  // The saved language where a sample offers it, else the first; again after a group is drawn.
  function initLang() {
    if (!lang) {
      lang = root.querySelector<HTMLElement>('.lang-tab')?.dataset.lang;
      try {
        const saved = localStorage.getItem(LANG_KEY);
        if (saved && root.querySelector(`.lang-tab[data-lang="${CSS.escape(saved)}"]`)) lang = saved;
      } catch {
        /* storage blocked: the first language it is */
      }
    }
    if (lang) setLang(lang);
  }
  initLang();
  const pickLang = (tab: HTMLElement) => {
    lang = tab.dataset.lang!;
    setLang(lang);
    try {
      localStorage.setItem(LANG_KEY, tab.dataset.lang!);
    } catch {
      /* not remembered, still switched */
    }
  };
  // Arrow keys, Home and End move between a tablist's tabs, switch the shared language and follow with focus.
  on<KeyboardEvent>(document, 'keydown', (e) => {
    const tab = (e.target as Element).closest<HTMLElement>('.lang-tab');
    if (!tab || e.altKey || e.ctrlKey || e.metaKey) return;
    const tabs = [...tab.closest('[role="tablist"]')!.querySelectorAll<HTMLElement>('.lang-tab')];
    const at = tabs.indexOf(tab);
    const next = e.key === 'ArrowRight' ? tabs[(at + 1) % tabs.length] : e.key === 'ArrowLeft' ? tabs[(at - 1 + tabs.length) % tabs.length] : e.key === 'Home' ? tabs[0] : e.key === 'End' ? tabs[tabs.length - 1] : null;
    if (!next) return;
    e.preventDefault();
    pickLang(next);
    next.focus();
  });
  // Copy confirmation is local to the button: the check shows for 1.6 s.
  on<MouseEvent>(document, 'click', (e) => {
    const target = e.target as Element;
    const tab = target.closest<HTMLElement>('.lang-tab');
    if (tab) {
      pickLang(tab);
      return;
    }
    const copy = target.closest<HTMLElement & { _t?: ReturnType<typeof setTimeout> }>('.code-copy');
    if (!copy) return;
    const pre = [...copy.closest('.code-block')!.querySelectorAll('pre')].find((p) => !p.hidden);
    if (!pre) return;
    navigator.clipboard
      ?.writeText(pre.textContent ?? '')
      .then(() => {
        copy.classList.add('copied');
        clearTimeout(copy._t);
        copy._t = setTimeout(() => copy.classList.remove('copied'), 1600);
      })
      .catch(() => {});
  });

  // ---------- start ----------
  const hash = hashId();
  if (hash && document.getElementById(hash)) {
    // A deep link: the browser has jumped to the section (or its stub); draw its group now.
    aim(hash);
    draw(hash);
  }
  measure();
  update();
  // A deep link lights its entry before any scrolling (the browser may not have jumped yet); the
  // spy takes over from the first scroll.
  if (items.has(hash)) {
    setActive(hash);
    edge = null;
    follow();
  }
  on(window, 'scroll', onScroll, { passive: true });
  on(window, 'resize', onResize);
  if (deferFirst) {
    const f = requestAnimationFrame(() =>
      setTimeout(() => {
        deferFirst = false;
        onResize();
      }),
    );
    cleanups.push(() => cancelAnimationFrame(f));
  }
  // Sections change height as fonts land and samples fill in; cached offsets go stale. The nav is
  // watched too: its height sets the offset.
  const ro = new ResizeObserver(onResize);
  ro.observe(document.body);
  if (header) ro.observe(header);
  cleanups.push(
    () => ro.disconnect(),
    () => frame && cancelAnimationFrame(frame),
  );

  return () => cleanups.forEach((fn) => fn());
}
