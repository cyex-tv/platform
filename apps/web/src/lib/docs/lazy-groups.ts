// Draws a GraphQL group on the client. The page holds the group's container ([data-lazy=id]) with
// one empty, sized stub per section (section.stub[id], its estimate in data-h); initDocs
// (behaviour.ts) calls `load(id)` as the reader nears the group, or as soon as a link points into
// it. This fetches the group's JSON, then swaps the stubs for the real sections in one go, each
// keeping its stub's estimate as its intrinsic size, so nothing on screen moves. Once drawn, the
// container fires `docs:drawn` (initDocs measures again and gives the samples their language).
import { flushSync, mount, unmount } from 'svelte';
import GroupBody from './GroupBody.svelte';
import { fetchGroup, isLazy, type NavEntry } from './lazy';

export function lazyGroups(root: ParentNode, known: string[], base: string, assets = '', fetcher: typeof fetch = fetch) {
  const started = new Map<string, Promise<void>>();
  const mounted: ReturnType<typeof mount>[] = [];

  function draw(target: HTMLElement, id: string, payload: Awaited<ReturnType<typeof fetchGroup>>) {
    const sizes: Record<string, NavEntry['h']> = {};
    for (const s of target.querySelectorAll<HTMLElement>('section.stub[data-h]')) {
      const [w, n] = s.dataset.h!.split(',').map(Number);
      sizes[s.id] = [w, n];
    }
    target.replaceChildren();
    mounted.push(mount(GroupBody, { target, props: { payload, known, base, sizes } }));
    flushSync();
    target.removeAttribute('data-lazy');
    target.dataset.drawn = '';
    target.dispatchEvent(new CustomEvent('docs:drawn', { bubbles: true, detail: { id } }));
  }

  // Failed: the stubs stay, with a way to try again at the top of the group. The next approach
  // or link into the group tries again too.
  function failed(target: HTMLElement, id: string) {
    started.delete(id);
    if (target.querySelector(':scope > .lazy-error')) return;
    const box = document.createElement('div');
    box.className = 'lazy-error';
    target.prepend(box);
    const m = mount(GroupBody, {
      target: box,
      props: {
        payload: null,
        known,
        base,
        onretry: () => {
          unmount(m);
          box.remove();
          void load(id);
        },
      },
    });
    mounted.push(m);
  }

  function load(id: string): Promise<void> {
    if (!isLazy(id)) return Promise.resolve();
    const target = root.querySelector<HTMLElement>(`[data-lazy="${CSS.escape(id)}"]`);
    if (!target) return Promise.resolve();
    let p = started.get(id);
    if (!p) {
      p = fetchGroup(id, assets, fetcher).then(
        (payload) => draw(target, id, payload),
        () => failed(target, id),
      );
      started.set(id, p);
    }
    return p;
  }

  return {
    load,
    destroy() {
      for (const m of mounted) unmount(m);
      mounted.length = 0;
      started.clear();
    },
  };
}
