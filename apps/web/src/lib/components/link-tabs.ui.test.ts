// Page tabs with icons: every icon tab keeps its words as its accessible name (the words may be hidden
// under 700px, where the icon is the tab and the name shows in a tooltip), the current one is marked,
// and the arrow keys move between them.
import { flushSync } from 'svelte';
import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import LinkTabs from './LinkTabs.svelte';

afterEach(cleanup);

const items = [
  { href: '/u?s=overview', label: 'Overview', icon: 'gauge' as const },
  { href: '/u', label: 'Uploaded emotes', icon: 'upload' as const, count: '12', current: true },
  { href: '/u?s=sets', label: 'Emote sets', icon: 'folder' as const },
];

describe('LinkTabs with icons', () => {
  it('gives each icon tab an icon and the label (and count) as its aria-label', () => {
    render(LinkTabs, { label: 'nora’s profile', items });
    const nav = screen.getByRole('navigation', { name: 'nora’s profile' });
    const links = [...nav.querySelectorAll('a')];
    expect(links.map((a) => a.getAttribute('aria-label'))).toEqual(['Overview', 'Uploaded emotes, 12', 'Emote sets']);
    for (const a of links) expect(a.querySelector('svg')).toBeTruthy();
  });

  it('marks only the current tab', () => {
    render(LinkTabs, { label: 'Sections', items });
    const current = screen.getByRole('navigation').querySelectorAll('[aria-current="page"]');
    expect(current.length).toBe(1);
    expect(current[0].getAttribute('aria-label')).toBe('Uploaded emotes, 12');
  });

  it('moves focus with the arrow keys', async () => {
    const user = userEvent.setup();
    render(LinkTabs, { label: 'Sections', items });
    screen.getByRole('link', { name: 'Overview' }).focus();
    await user.keyboard('{ArrowRight}');
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Uploaded emotes, 12');
    await user.keyboard('{End}');
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Emote sets');
  });

  it('a tab without an icon stays words only', () => {
    render(LinkTabs, { label: 'Sections', items: [{ href: '/a', label: 'Emotes' }] });
    const a = screen.getByRole('link', { name: 'Emotes' });
    expect(a.getAttribute('aria-label')).toBeNull();
    expect(a.querySelector('svg')).toBeNull();
  });

  // Icon-only is decided by whether the labelled row fits, not by a fixed width.
  it('keeps the words when the labelled row fits and drops them to icons when it overflows', () => {
    const widths = { scroll: 800, client: 900 };
    const scroll = vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(() => widths.scroll);
    const client = vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => widths.client);
    let notify: () => void = () => {};
    vi.stubGlobal('ResizeObserver', class { constructor(cb: () => void) { notify = cb; } observe() {} disconnect() {} });
    try {
      render(LinkTabs, { label: 'Sections', items });
      const nav = screen.getByRole('navigation');
      expect(nav.getAttribute('data-fit')).toBe('full');
      widths.client = 700;
      notify();
      expect(nav.getAttribute('data-fit')).toBe('compact');
      widths.client = 900;
      notify();
      expect(nav.getAttribute('data-fit')).toBe('full');
      // Every tab still names itself when the words are hidden.
      expect(screen.getAllByRole('link').map((a) => a.getAttribute('aria-label'))).toEqual(['Overview', 'Uploaded emotes, 12', 'Emote sets']);
    } finally {
      scroll.mockRestore();
      client.mockRestore();
      vi.unstubAllGlobals();
    }
  });
});

describe('LinkTabs overflow', () => {
  it('fades the end the row can still scroll to, and scrolls only the row (never the page) to the current tab', () => {
    vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(() => 900);
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => 300);
    const into = vi.fn();
    (HTMLElement.prototype as unknown as { scrollIntoView: unknown }).scrollIntoView = into;
    try {
      render(LinkTabs, { label: 'Sections', items });
      expect(into).not.toHaveBeenCalled();
      const nav = screen.getByRole('navigation');
      expect(nav.classList.contains('fade-end')).toBe(true);
      expect(nav.classList.contains('fade-start')).toBe(false);
    } finally {
      vi.restoreAllMocks();
      delete (HTMLElement.prototype as unknown as { scrollIntoView?: unknown }).scrollIntoView;
    }
  });
  it('leaves a row the reader scrolled where they put it', async () => {
    vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(() => 900);
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => 300);
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(() => 100);
    vi.spyOn(HTMLElement.prototype, 'offsetLeft', 'get').mockImplementation(function (this: HTMLElement) {
      const p = this.parentElement;
      return p?.tagName === 'NAV' ? [...p.children].indexOf(this) * 100 : 0;
    });
    try {
      const many = Array.from({ length: 9 }, (_, i) => ({ href: `/t${i}`, label: `T${i}`, current: i === 8 }));
      render(LinkTabs, { label: 'Sections', items: many });
      const nav = screen.getByRole('navigation');
      await new Promise((r) => setTimeout(r, 0));
      flushSync();
      expect(nav.scrollLeft).toBeGreaterThan(0);
      nav.scrollLeft = 0;
      nav.dispatchEvent(new Event('scroll'));
      flushSync();
      await new Promise((r) => setTimeout(r, 0));
      expect(nav.scrollLeft).toBe(0);
    } finally {
      vi.restoreAllMocks();
    }
  });
});
