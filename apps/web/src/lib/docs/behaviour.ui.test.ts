import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initDocs } from './behaviour';

const motion = vi.hoisted(() => ({ still: true }));
vi.mock('$lib/media.svelte', async (real) => ({ ...(await real<typeof import('$lib/media.svelte')>()), stillNow: () => motion.still }));

const PAGE = `
<div class="docs">
  <aside class="docs-nav">
    <div class="nav-search"><input aria-label="Filter" /><span class="nav-kbd"></span><button class="input-clear" type="button">Clear</button></div>
    <nav class="nav-scroll">
      <p data-filter-status></p>
      <div class="nav-group"><a class="nav-item" href="#emotes">Emotes</a><a class="nav-item" href="#sets" data-search="collections">Sets</a></div>
      <div class="nav-group"><a class="nav-item" href="#admin-users">Admin users</a></div>
      <p class="nav-empty" hidden></p>
    </nav>
  </aside>
  <main>
    <section id="emotes">Emotes</section>
    <section id="sets">Sets</section>
    <section id="admin-users">Admin users</section>
    <div class="code-block" role="tablist">
      <button class="lang-tab" data-lang="curl" role="tab" aria-selected="true">curl</button>
      <button class="lang-tab" data-lang="js" role="tab" aria-selected="false">JS</button>
      <button class="lang-tab" data-lang="py" role="tab" aria-selected="false">Python</button>
      <pre data-lang="curl">curl x</pre><pre data-lang="js">fetch x</pre><pre data-lang="py">requests x</pre>
    </div>
  </main>
</div>`;

let stop: () => void;
const input = () => document.querySelector<HTMLInputElement>('.nav-search input')!;
const item = (id: string) => document.querySelector<HTMLElement>(`a.nav-item[href="#${id}"]`)!;
const visiblePre = () => [...document.querySelectorAll<HTMLElement>('pre')].filter((p) => !p.hidden).map((p) => p.dataset.lang);

beforeEach(() => {
  document.body.innerHTML = PAGE;
  localStorage.clear();
  sessionStorage.clear();
  stop = initDocs(document, { headerOffset: 0 });
});
afterEach(() => stop());

describe('picking an entry', () => {
  const frame = () => new Promise((r) => requestAnimationFrame(() => r(0)));
  afterEach(() => history.replaceState(null, '', '/'));

  // jsdom has no layout, so the page is always at its end here: the case where no section can get up to the header.
  it('lights the one picked, also at the end of the page, until the reader scrolls on', async () => {
    Element.prototype.scrollIntoView = vi.fn();
    item('sets').click();
    await frame();
    await frame();
    expect(item('sets').classList.contains('active')).toBe(true);
    expect(item('admin-users').classList.contains('active')).toBe(false);
    window.dispatchEvent(new Event('wheel'));
    window.dispatchEvent(new Event('scroll'));
    await frame();
    await frame();
    expect(item('admin-users').classList.contains('active')).toBe(true);
  });

  // html's scroll-padding (docs.css) already leaves the header's room, and the index counts with that alone.
  it('no section on these pages adds room of its own over its title', () => {
    for (const f of readdirSync('src', { recursive: true }) as string[]) {
      if (!f.endsWith('.svelte')) continue;
      const text = readFileSync(join('src', f), 'utf8');
      if (text.includes('initDocs(')) expect(text, f).not.toMatch(/scroll-margin-top:\s*(?!0;)/);
    }
  });
});

describe('docs filter', () => {
  it('narrows the index to entries whose own text matches, and says how many', async () => {
    const user = userEvent.setup();
    await user.type(input(), 'set');
    expect(item('sets').hidden).toBe(false);
    expect(item('emotes').hidden).toBe(true);
    expect(item('admin-users').hidden).toBe(true);
    expect(document.querySelectorAll('.nav-group')[1].hasAttribute('hidden')).toBe(true); // an empty group goes
    expect(document.querySelector('[data-filter-status]')!.textContent).toBe('1 entry matches');
    expect(document.querySelector('.nav-search')!.classList.contains('has-value')).toBe(true); // the clear button in the hint's place
  });

  it('matches the hidden search words too', async () => {
    const user = userEvent.setup();
    await user.type(input(), 'collections');
    expect(item('sets').hidden).toBe(false);
  });

  it('says so when nothing matches, and clearing brings everything back', async () => {
    const user = userEvent.setup();
    await user.type(input(), 'zzz');
    expect(document.querySelector<HTMLElement>('.nav-empty')!.hidden).toBe(false);
    expect(document.querySelector('.nav-empty')!.textContent).toContain('zzz');
    expect(document.querySelector('[data-filter-status]')!.textContent).toBe('Nothing matches');
    await user.click(document.querySelector('.input-clear')!);
    expect(input().value).toBe('');
    expect([...document.querySelectorAll<HTMLElement>('.nav-item')].every((a) => !a.hidden)).toBe(true);
    expect(document.querySelector<HTMLElement>('.nav-empty')!.hidden).toBe(true);
  });

  it('Ctrl+K focuses the filter, and Escape in it clears and leaves', async () => {
    const user = userEvent.setup();
    await user.keyboard('{Control>}k{/Control}');
    expect(document.activeElement).toBe(input());
    await user.keyboard('emo');
    expect(item('sets').hidden).toBe(true);
    await user.keyboard('{Escape}');
    expect(input().value).toBe('');
    expect(document.activeElement).not.toBe(input());
    expect(item('sets').hidden).toBe(false);
  });
});

describe('code sample tabs', () => {
  it('start on the first language and switch every sample at once', async () => {
    const user = userEvent.setup();
    expect(visiblePre()).toEqual(['curl']);
    await user.click(document.querySelector('[data-lang="py"].lang-tab')!);
    expect(visiblePre()).toEqual(['py']);
    expect(localStorage.getItem('cyexDocsLang')).toBe('py');
  });

  it('arrow keys, Home and End move between tabs and wrap', async () => {
    const user = userEvent.setup();
    document.querySelector<HTMLElement>('.lang-tab')!.focus();
    await user.keyboard('{ArrowLeft}');
    expect(visiblePre()).toEqual(['py']);
    expect(document.activeElement).toBe(document.querySelector('[data-lang="py"].lang-tab'));
    await user.keyboard('{ArrowRight}');
    expect(visiblePre()).toEqual(['curl']);
    await user.keyboard('{End}');
    expect(visiblePre()).toEqual(['py']);
    await user.keyboard('{Home}');
    expect(visiblePre()).toEqual(['curl']);
  });

  it('remembers the choice on the next visit, and ignores a saved language the page lacks', () => {
    stop();
    document.body.innerHTML = PAGE;
    localStorage.setItem('cyexDocsLang', 'js');
    stop = initDocs(document, { headerOffset: 0 });
    expect(visiblePre()).toEqual(['js']);
    stop();
    document.body.innerHTML = PAGE;
    localStorage.setItem('cyexDocsLang', 'cobol');
    stop = initDocs(document, { headerOffset: 0 });
    expect(visiblePre()).toEqual(['curl']);
  });
});

describe('cleanup', () => {
  it('removes its listeners', async () => {
    const user = userEvent.setup();
    stop();
    await user.keyboard('{Control>}k{/Control}');
    expect(document.activeElement).not.toBe(input());
    stop = initDocs(document, { headerOffset: 0 });
  });
});

describe('# links', () => {
  it('an index entry scrolls to its section and writes the address without a history entry', async () => {
    const user = userEvent.setup();
    const hashes: string[] = [];
    const scrolled: string[] = [];
    const spy = vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(function (this: Element) {
      scrolled.push(this.id);
    });
    stop();
    document.body.innerHTML = PAGE;
    stop = initDocs(document, { headerOffset: 0, setHash: (h) => hashes.push(h) });
    await user.click(item('sets'));
    expect(hashes).toEqual(['#sets']);
    await vi.waitFor(() => expect(scrolled[0]).toBe('sets'));
    expect(new Set(scrolled)).toEqual(new Set(['sets']));
    expect(location.hash).toBe(''); // the default navigation was replaced
    spy.mockRestore();
  });

  // The sections passed on the way down take their real heights, so the one picked moves while the page travels.
  describe('the way there', () => {
    let y = 0;
    let height = 5000; // where the section is, from the top of the page
    const seen: number[] = [];
    beforeEach(() => {
      motion.still = false;
      y = 0;
      height = 5000;
      seen.length = 0;
      vi.spyOn(window, 'scrollY', 'get').mockImplementation(() => y);
      vi.spyOn(document.documentElement, 'scrollHeight', 'get').mockReturnValue(20000);
      document.getElementById('sets')!.getBoundingClientRect = () => ({ top: height - y }) as DOMRect;
      vi.spyOn(window, 'scrollTo').mockImplementation(((o: ScrollToOptions) => {
        y = o.top!;
        seen.push(y);
        if (y > 1000) height = 4200; // shorter than they were estimated
      }) as typeof window.scrollTo);
      vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(() => {
        seen.push((y = height));
      });
    });
    afterEach(() => {
      motion.still = true;
      vi.restoreAllMocks();
      history.replaceState(null, '', '/');
    });

    it('follows a section that moves, without going past it and back', async () => {
      item('sets').click();
      await vi.waitFor(() => expect(y).toBe(4200), 2000);
      expect(seen.length).toBeGreaterThan(5);
      expect(seen).toEqual([...seen].sort((a, b) => a - b)); // only ever down
      expect(Math.max(...seen)).toBe(4200);
    });

    it('lets go as soon as the reader scrolls', async () => {
      item('sets').click();
      await vi.waitFor(() => expect(seen.length).toBeGreaterThan(2));
      window.dispatchEvent(new Event('wheel'));
      const at = y;
      await new Promise((r) => setTimeout(r, 900));
      expect(y).toBe(at);
    });

    it('goes there at once under reduced motion', () => {
      motion.still = true;
      item('sets').click();
      expect(seen).toEqual([5000]);
    });
  });
});

describe('drawn-later groups', () => {
  // Every group is open; a GraphQL group holds sized stubs until it is drawn.
  const LAZY = `
<div class="docs">
  <aside class="docs-nav">
    <div class="nav-search"><input aria-label="Filter" /><span class="nav-kbd"></span><button class="input-clear" type="button">Clear</button></div>
    <nav class="nav-scroll">
      <p data-filter-status></p>
      <div class="nav-group"><div class="nav-group-title">GraphQL types</div><a class="nav-item" href="#gql-type-Emote" data-search="graphql type object">Emote</a></div>
      <p class="nav-empty" hidden></p>
    </nav>
  </aside>
  <main>
    <div class="op-group" id="gql-types">
      <h2 class="op-group-title">GraphQL types</h2>
      <div class="op-group-body" data-lazy="gql-types"><section class="op stub" id="gql-type-Emote" data-h="300,400"></section></div>
    </div>
  </main>
</div>`;
  const drawn: string[] = [];
  const load = async (id: string) => {
    drawn.push(id);
    const body = document.querySelector<HTMLElement>('[data-lazy="gql-types"]')!;
    body.innerHTML = '<section class="op" id="gql-type-Emote"><h3 class="op-title">Emote<a class="hash-link" href="#gql-type-Emote">#</a></h3></section>';
    body.removeAttribute('data-lazy');
    // Drawn, the section sits below where the jump left it (its neighbours took their real sizes).
    document.getElementById('gql-type-Emote')!.getBoundingClientRect = () => ({ top: 300 }) as DOMRect;
    body.dispatchEvent(new CustomEvent('docs:drawn', { bubbles: true, detail: { id } }));
  };
  // A stand-in IntersectionObserver: the test says when the group comes near.
  let near: (() => void) | undefined;
  class IO {
    constructor(private cb: IntersectionObserverCallback) {}
    observe(el: Element) {
      near = () => this.cb([{ isIntersecting: true, target: el } as unknown as IntersectionObserverEntry], this as unknown as IntersectionObserver);
    }
    unobserve() {}
    disconnect() {}
  }
  let scrolled: string[] = [];
  const open = (opts = {}) => {
    stop();
    document.body.innerHTML = LAZY;
    drawn.length = 0;
    scrolled = [];
    near = undefined;
    stop = initDocs(document, { headerOffset: 0, load, setHash: () => {}, ...opts });
  };
  beforeEach(() => {
    vi.stubGlobal('IntersectionObserver', IO);
    vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(function (this: Element) {
      scrolled.push(this.id);
    });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('shows no collapse or load controls: the group stands open, its sections stubbed', () => {
    open();
    expect(document.querySelector('[data-group-toggle], [aria-expanded], .nav-tools')).toBeNull();
    expect(document.getElementById('gql-type-Emote')!.classList.contains('stub')).toBe(true);
  });

  it('draws nothing until the group comes within reach, then draws it once', async () => {
    open();
    expect(drawn).toEqual([]);
    near!();
    await Promise.resolve();
    expect(drawn).toEqual(['gql-types']);
    expect(document.getElementById('gql-type-Emote')!.classList.contains('stub')).toBe(false);
  });

  it('finds an entry by the index alone, and a click on it draws the group at once and lands on it', async () => {
    const user = userEvent.setup();
    open();
    await user.type(input(), 'object');
    expect(item('gql-type-Emote').hidden).toBe(false);
    expect(drawn).toEqual([]); // filtering needs only the index
    await user.click(item('gql-type-Emote'));
    await Promise.resolve();
    expect(drawn).toEqual(['gql-types']);
    expect(scrolled.length).toBeGreaterThanOrEqual(2); // the stub, then the drawn section
    expect(new Set(scrolled)).toEqual(new Set(['gql-type-Emote']));
  });

  it('a deep link into an undrawn group draws it on load, lights its entry and lands on it again', async () => {
    location.hash = '#gql-type-Emote';
    open();
    await Promise.resolve();
    expect(drawn).toEqual(['gql-types']);
    expect(item('gql-type-Emote').classList.contains('active')).toBe(true);
    expect(scrolled[0]).toBe('gql-type-Emote'); // the browser jumped to the stub; this lands on the section
    location.hash = '';
  });

  it('a heading # link writes its own address', async () => {
    const user = userEvent.setup();
    const hashes: string[] = [];
    open({ setHash: (h: string) => hashes.push(h) });
    near!();
    await Promise.resolve();
    await user.click(document.querySelector('.hash-link')!);
    expect(hashes).toEqual(['#gql-type-Emote']);
  });
});
