// Filter rows read one control height, --ctl-h (tool.css): fields, selects, buttons, the date button and the
// person picker are all it, so a row that mixes them is level (the audit log's "Any actor" was 34px beside 40px
// neighbours). jsdom has no layout, so the rules are checked here and the heights are measured in the running app.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');

const sources = import.meta.glob(['/src/**/*.svelte', '/src/**/*.css'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
const svelteFiles = Object.entries(sources).filter(([p]) => p.endsWith('.svelte'));

type El = { tag: string; classes: string[]; parent: El | null; ok: boolean; line: number };
const VOID = new Set(['input', 'br', 'img', 'hr', 'meta', 'link', 'source', 'path', 'circle', 'rect', 'line', 'use']);
const INLINE_WRAP = new Set(['span', 'label']);
/** Elements of a Svelte file's markup (script and style cut out), with their static classes and parents. */
export function elements(src: string): El[] {
  const markup = src.replace(/<script[\s\S]*?<\/script>/g, (m) => m.replace(/[^\n]/g, ' ')).replace(/<style[\s\S]*?<\/style>/g, (m) => m.replace(/[^\n]/g, ' '))
    // A snippet handed to a component is its own container, not part of the row of its neighbours: read it as an element.
    .replace(/\{#snippet[^}]*\}/g, '<snippet-frame>')
    .replace(/\{\/snippet\}/g, '</snippet-frame>');
  const tok =/<!--([\s\S]*?)-->|<\/([A-Za-z][\w:.-]*)\s*>|<([A-Za-z][\w:.-]*)((?:[^>"'{]|"[^"]*"|'[^']*'|\{(?:[^{}]|\{(?:[^{}]|\{[^{}]*\})*\})*\})*?)(\/?)>/g;
  const out: El[] = [];
  const stack: El[] = [];
  let optOut = false;
  for (let m: RegExpExecArray | null; (m = tok.exec(markup)); ) {
    if (m[1] !== undefined) {
      if (/ctl-row:\s*ok/.test(m[1])) optOut = true;
    } else if (m[2]) {
      for (let i = stack.length - 1; i >= 0; i--) if (stack[i].tag === m[2]) { stack.length = i; break; }
    } else {
      const tag = m[3];
      const cls = /\sclass="([^"]*)"/.exec(m[4])?.[1] ?? '';
      const line = markup.slice(0, m.index).split('\n').length;
      const el: El = { tag, classes: cls.replace(/\{[^}]*\}/g, ' ').split(/\s+/).filter(Boolean), parent: stack[stack.length - 1] ?? null, ok: optOut, line };
      optOut = false;
      out.push(el);
      if (!VOID.has(tag.toLowerCase()) && !m[5]) stack.push(el);
    }
  }
  return out;
}
/** The row elements a control counts in: its parent, and further up through inline wrappers (span, label). */
function rowsOf(el: El): El[] {
  const rows: El[] = [];
  for (let p = el.parent, i = 0; p && i < 4; p = p.parent, i++) {
    rows.push(p);
    if (!INLINE_WRAP.has(p.tag)) break;
  }
  return rows;
}
const SIZED_ROW = ['ui-row', 'ui-compact', 'adm-toolbar', 'adm-lv'];
/** A small button and a field in one row, outside a row that sets the height (.ui-row, a compact row, a label/value row). */
export function mixedRows(src: string): number[] {
  const els = elements(src);
  const isField = (e: El) => e.classes.includes('ui-input') && ['input', 'select', 'textarea'].includes(e.tag);
  const isSmall = (e: El) => e.classes.includes('ui-btn') && e.classes.includes('small');
  const fields = new Map<El, El>();
  const smalls = new Map<El, El>();
  for (const e of els) {
    if (isField(e)) for (const r of rowsOf(e)) fields.set(r, e);
    if (isSmall(e)) for (const r of rowsOf(e)) smalls.set(r, e);
  }
  // tool.css lines a small button up with a field it follows (.ui-input ~ .ui-btn.small), also through a wrapper.
  const follows = (btn: El) => {
    for (let x: El | null = btn, i = 0; x && i < 4; x = x.parent, i++) {
      if (x.parent && els.some((f) => isField(f) && f.parent === x!.parent && els.indexOf(f) < els.indexOf(x!))) return true;
      if (x.parent && !INLINE_WRAP.has(x.parent.tag) && x !== btn) break;
    }
    return false;
  };
  const hits = new Set<number>();
  for (const [row, btn] of smalls) {
    if (!fields.has(row) || follows(btn)) continue;
    let sized = false;
    for (let p: El | null = row; p && !sized; p = p.parent) sized = p.ok || p.classes.some((c) => SIZED_ROW.includes(c));
    if (!sized && !btn.ok) hits.add(btn.line);
  }
  return [...hits].sort((a, b) => a - b);
}

/** Control heights written as a literal in a rule for fields and buttons. The rows read tokens; an exception is listed here with why. */
const LITERAL = /^[^{}]*(?:\binput\b|\bselect\b|\btextarea\b|\bbutton\b|\.ui-btn|\.ui-input|\.btn\b|\.input\b)[^{}]*$/;
const ALLOWED_LITERALS: Record<string, string> = {
  // Menus and popups own their sizes (the compact menu rows and their find fields).
  'browse/TileMenu.svelte': 'menu find field',
  'components/Dialog.svelte': 'dialog chrome',
  'editor/Timeline.svelte': 'editor timeline number field (a dense tool, not a form row)',
  'editor/Stage.svelte': 'editor zoom buttons',
  'shell/HeaderSearch.svelte': 'header search field',
  'tool/Confirm.svelte': 'confirm bubble button',
  'browse/BrowseGrid.svelte': 'the tile add button sits on the tile, not in a row',
  'admin/HoldersTable.svelte': 'table header sort button',
  'paint-studio/ui/Library.svelte': 'studio library nav',
  'routes/sets/[id]/+page.svelte': 'search-in-set field, alone in its row',
};
export function literalHeights(src: string): string[] {
  const css = [...src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n');
  const found: string[] = [];
  for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    // The touch prefix (html[data-input='touch'], lib/shell/input.ts) is not a field: it only says when the rule applies.
    const sel = m[1].trim();
    if (!LITERAL.test(sel.replace(/(?::global\()?html\[data-input='touch'\]\)?/g, ''))) continue;
    const d = /(?:^|[;\s])(?:min-)?height:\s*(28|30|36|38)px/.exec(m[2]);
    if (d) found.push(`${sel} { ${d[0].trim()} }`);
  }
  return found;
}

describe('rows cannot mix control heights', () => {
  it('a .ui-btn.small never shares a row with a non-compact .ui-input unless the row sets the height', () => {
    const bad = svelteFiles.flatMap(([p, s]) => mixedRows(s).map((l) => `${p.replace('/src/', '')}:${l}`));
    expect(bad, 'put the row in .ui-row (or .ui-compact / .adm-toolbar), drop .small, or add <!-- ctl-row: ok --> before a real exception').toEqual([]);
  });
  it('the scan itself sees the known bad shapes', () => {
    expect(mixedRows('<div><button class="ui-btn small">Go</button><input class="ui-input" /></div>')).toEqual([1]);
    expect(mixedRows('<div><input class="ui-input" /><button class="ui-btn small">Go</button></div>')).toEqual([]); // tool.css: a button after a field
    expect(mixedRows('<div><span><button class="ui-btn small">7</button></span><label><input class="ui-input" /></label></div>')).toEqual([1]);
    expect(mixedRows('<div class="ui-row"><input class="ui-input" /><button class="ui-btn small">Go</button></div>')).toEqual([]);
    expect(mixedRows('<div class="adm-toolbar"><input class="ui-input" /><button class="ui-btn small">Go</button></div>')).toEqual([]);
    expect(mixedRows('<div><input class="ui-input" /><button class="ui-btn">Go</button></div>')).toEqual([]);
    expect(mixedRows('<div><input class="ui-input" />\n<!-- ctl-row: ok -->\n<button class="ui-btn small">Go</button></div>')).toEqual([]);
    expect(mixedRows('<form><label><input class="ui-input" /></label><footer><button class="ui-btn small">Go</button></footer></form>')).toEqual([]);
  });
  it('fields and buttons take their height from the tokens, not a literal 28, 30, 36 or 38px', () => {
    const bad = svelteFiles.flatMap(([p, s]) => {
      const key = p.replace('/src/lib/components/', '').replace('/src/lib/', '').replace('/src/', '');
      return key in ALLOWED_LITERALS ? [] : literalHeights(s).map((x) => `${key}: ${x}`);
    });
    expect(bad, 'use var(--ctl-h) / var(--ctl-s), or list the file in ALLOWED_LITERALS with the reason').toEqual([]);
  });
  it('the literal-height scan sees a literal and ignores tokens', () => {
    expect(literalHeights('<style>.a input { height: 30px; } .b button { height: var(--ctl-s); } .c { height: 30px; }</style>')).toHaveLength(1);
  });
});

describe('one control height', () => {
  it('tool.css defines it, with the compact and touch sizes, and fields and buttons read it', () => {
    const css = src('../../tool.css');
    expect(css).toMatch(/:root\s*\{\s*--ctl-d:\s*36px;\s*--ctl-h:\s*var\(--ctl-d\);\s*--ctl-s:\s*32px/);
    expect(css).toMatch(/\.ui-btn\.small\s*\{\s*height:\s*var\(--ctl-s\)/);
    expect(css).toMatch(/\.adm-toolbar,\s*\.ui-compact\s*\{\s*--ctl-h:\s*var\(--ctl-s\)/);
    expect(css).toMatch(/\.ui-btn\s*\{[^}]*height:\s*var\(--ctl-h\)/);
    expect(css).toMatch(/input\.ui-input, select\.ui-input\s*\{\s*height:\s*var\(--ctl-h\)/);
    expect(css).toMatch(/html\[data-input='touch'\], html\[data-input='touch'\] \.adm-toolbar, html\[data-input='touch'\] \.ui-compact \{ --ctl-d: 44px; --ctl-h: 44px/);
  });
  it('one font size and one icon size per button class', () => {
    const css = src('../../tool.css');
    expect(css).toMatch(/\.ui-btn > svg \{ width: 16px; height: 16px; \}/);
    expect(css).toMatch(/\.ui-btn\.small > svg \{ width: 14px; height: 14px; \}/);
    expect(src('./Segmented.svelte')).not.toMatch(/font-size:\s*14\.5px/);
    expect(src('../../app.css')).toMatch(/\.btn-s > svg \{ width: 16px; height: 16px; \}/);
  });
  it('fields read the field text size on a mouse; touch gets 16px from app.css', () => {
    expect(src('../../app.css')).toMatch(/html\[data-input='touch'\] input:not\([^)]*\)[^{]*\{[^}]*font-size: 16px !important/);
    for (const f of ['./browse/SearchField.svelte', './Pagination.svelte', './TagInput.svelte']) {
      expect(src(f).match(/<style>[\s\S]*<\/style>/)?.[0]).not.toMatch(/font-size:\s*16px/);
    }
  });
  it('the person picker, the date button and the range button follow it', () => {
    const uf = src('./UserFilter.svelte');
    expect(uf).not.toMatch(/height:\s*3[46]px/);
    expect(uf.match(/height:\s*var\(--ctl-h, 32px\)/g)?.length).toBe(4);
    // The input is the row height too, not the field's height less its border (30px in a 32px toolbar).
    expect(uf).toMatch(/\n  input \{[^}]*height: var\(--ctl-h, 32px\);[^}]*margin-block: -1px/);
    expect(uf).not.toMatch(/\n  input \{[^}]*height: 100%/);
    expect(src('./DateField.svelte')).toMatch(/\.date\.ui-btn\s*\{\s*height:\s*var\(--ctl-h, 36px\)/);
    expect(src('../profile/DateRangePicker.svelte')).toMatch(/\.ui-btn\.trig\s*\{[^}]*height:\s*var\(--ctl-h, 32px\)/);
  });
  it('the set emotes filter field reads the token', () => {
    expect(src('../tool/SetEmotes.svelte')).toMatch(/\.filter\s*\{[^}]*height:\s*var\(--ctl-h\)/);
    expect(src('../tool/SetEmotes.svelte')).not.toMatch(/\.filter\s*\{[^}]*height:\s*\d+px/);
  });
  it('the audit log row no longer sets heights of its own', () => {
    expect(src('../../routes/(tool)/admin/audit/+page.svelte')).not.toMatch(/\.filters[^{]*\{[^}]*height:/);
  });
});

describe('menu rows, small buttons and tabs share the scale', () => {
  const css = (f: string) => src(f).match(/<style>[\s\S]*<\/style>/)?.[0] ?? '';
  it('the notification rows are at least 40px at the menu text size (two lines at most), with 32px buttons', () => {
    const row = css('../account/NotificationRow.svelte');
    expect(row).toMatch(/\.main \{[^}]*height: 40px;[^}]*font-size: var\(--t-nav\)/);
    expect(row).toMatch(/line-clamp: 2/);
    expect(row).toMatch(/\.mark \{[^}]*width: var\(--ctl-s\); height: var\(--ctl-s\)/);
    const bell = css('../account/NotificationBell.svelte');
    expect(bell).toMatch(/\.markall \{ height: var\(--ctl-s\)/);
    expect(bell).toMatch(/\.retry \{ height: var\(--ctl-s\)/);
    expect(bell).not.toMatch(/height: 24px|min-height: 24px/);
  });
  it('the tile add and more buttons and the chat tool buttons are --ctl-s', () => {
    const grid = css('./browse/BrowseGrid.svelte');
    expect(grid).toMatch(/\.more \{[^}]*width: var\(--ctl-s\); height: var\(--ctl-s\)/);
    expect(grid).toMatch(/\.add \{[^}]*width: var\(--ctl-s\); height: var\(--ctl-s\)/);
    expect(css('./emote/EmoteChatLine.svelte')).toMatch(/\.tool \{[^}]*width: var\(--ctl-s\); height: var\(--ctl-s\)/);
  });
  it('tabs and switches read the row height; chips are 32px with the button radius', () => {
    expect(css('./emote/EmoteView.svelte')).toMatch(/\.tabbtn \{[^}]*height: var\(--ctl-h\)/);
    const tool = src('../../tool.css');
    expect(tool).toMatch(/\.ui-switch \{[^}]*width: 40px; height: var\(--ctl-h\)/);
    expect(tool).toMatch(/\.ui-switch::before \{[^}]*top: calc\(50% - 10px\)/);
    expect(css('./Chip.svelte')).toMatch(/height: 32px[^}]*border-radius: var\(--radius-btn\)/);
    for (const f of ['../admin/subscribers/StepCard.svelte', '../../routes/(tool)/admin/events/[id]/GiftGoalsTab.svelte']) {
      expect(css(f)).toMatch(/\.chip \{[^}]*min-height: var\(--ctl-s, 32px\)[^}]*border-radius: var\(--radius-btn\)/);
    }
  });
  it('no 7px paddings are left in the segmented control', () => {
    expect(css('./Segmented.svelte')).not.toMatch(/7px/);
  });
});

describe('Row actions and touch targets share one size', () => {
  const read = (f: string) => src(f);
  const classes = (f: string) => elements(read(f)).filter((e) => e.classes.includes('ui-btn') || e.tag === 'Confirm');
  it('the account, editors, channel, emote and set rows use 36px buttons, never .small', () => {
    const files = [
      '../account/ApiTokenPanel.svelte', '../account/DataPanel.svelte', '../account/DeleteAccount.svelte', '../account/AccountSection.svelte',
      '../profile/sections/EditorsSection.svelte',
    ];
    for (const f of files) expect(classes(f).filter((e) => e.classes.includes('small')).map((e) => `${f}:${e.line}`), f).toEqual([]);
    expect(read('../account/DeveloperKeysPanel.svelte')).not.toMatch(/ui-btn (?:secondary|ghost) small/);
    expect(read('../account/ChannelWebhooks.svelte')).not.toMatch(/class="ui-btn secondary small" type="button" aria-expanded=\{open\}/);
    expect(read('../../routes/(tool)/me/sets/[id]/+page.svelte')).not.toMatch(/ui-btn secondary small"[^>]*useOn/);
    expect(read('../profile/sections/EditorsSection.svelte')).not.toMatch(/<IconButton icon="pencil" size="s"/);
  });
  it('touch gives small buttons, the related links, the page back link and the tag remove button a 44px hit area', () => {
    const tool = src('../../tool.css');
    expect(tool).toMatch(/html\[data-input='touch'\] \.ui-btn \{ min-height: 44px; \}/);
    expect(tool).toMatch(/html\[data-input='touch'\] \.ui-btn\.small::after \{ inset: -6px 0; \}/);
    expect(read('../../routes/(tool)/me/subscription/+page.svelte')).toMatch(/html\[data-input='touch'\]\) \.more a \{ min-height: 44px; \}/);
    expect(read('../tool/PageHead.svelte')).toMatch(/html\[data-input='touch'\]\) \.back \{ min-height: 44px; \}/);
    expect(read('./TagInput.svelte')).toMatch(/\.x \{ width: 28px; height: 28px; \}[\s\S]*\.x::after \{ inset: -8px; \}/);
  });
});

describe('icon-only segmented options', () => {
  it('mark the picked one with the accent fill, since there is no label to turn bold', () => {
    const seg = src('./Segmented.svelte');
    expect(seg).toMatch(/\.compact button\[aria-checked='true'\] \{ background: var\(--accent-dim\); \}/);
    expect(seg).toMatch(/\.iconly button\[aria-checked='true'\] \{ background: var\(--accent-dim\); \}/);
  });
});

describe('the emote page tab row', () => {
  it('pages with 36px icon buttons, the height of the tabs beside them', () => {
    expect(src('./emote/Pager.svelte')).not.toMatch(/size="s"/);
    expect(src('./emote/EmoteView.svelte')).toMatch(/\.tabbtn \{[^}]*height: var\(--ctl-h\)/);
  });
});

describe('dialog buttons', () => {
  it('a solid button wears the outline of the ones beside it, so it doesn’t look taller', () => {
    expect(src('../../tool.css')).toMatch(/\.ui-dialog footer \.ui-btn\.primary \{ border-color: var\(--border-strong\); background-clip: padding-box; \}/);
  });
});

describe('one menu recipe', () => {
  const app = src('../../app.css');
  const css = (f: string) => src(f).match(/<style>[\s\S]*<\/style>/)?.[0] ?? '';
  it('app.css sets the row: 28px (--menu-row) of 13px text, 3px corners, 44px on touch', () => {
    expect(app).toMatch(/\.ui-menu-item \{[^}]*min-height: var\(--menu-row\);[^}]*border-radius: var\(--radius\);[^}]*font-size: var\(--menu-text\)/);
    expect(app).toMatch(/\.ui-menu \{[^}]*padding: var\(--menu-pad\);[^}]*border-radius: var\(--radius\)/);
    expect(app).toMatch(/html\[data-input='touch'\] \.ui-menu-item \{ min-height: var\(--menu-row-touch\)/);
    const tokens = src('../../tokens.css');
    expect(tokens).toMatch(/--menu-row: 28px;/);
    expect(tokens).toMatch(/--menu-row-touch: 44px;/);
    expect(tokens).toMatch(/--menu-text: var\(--t-fine\);/);
    expect(tokens).toMatch(/--radius: 3px;/);
  });
  it('the context menus use the shared classes and keep no row size of their own', () => {
    for (const f of ['./browse/TileMenu.svelte', '../sets/SetMenu.svelte', '../tool/SetEmoteMenu.svelte']) {
      expect(src(f), f).toMatch(/class="ui-menu menu"/);
      expect(src(f), f).toMatch(/class="ui-menu-item item/);
      expect(css(f), f).not.toMatch(/min-height:\s*(28|44)px/);
    }
  });
  it('the account menu and the window menu read the same row, not 30px or 14px', () => {
    expect(css('../shell/AccountLinks.svelte')).toMatch(/\.acct \{ --row: var\(--menu-row\);[^}]*font-size: var\(--menu-text\)/);
    const win = css('./browse/WindowMenu.svelte');
    expect(win).toMatch(/\.item \{[^}]*min-height: var\(--menu-row\);[^}]*font-size: var\(--menu-text\)/);
    expect(win).toMatch(/html\[data-input='touch'\]\) \.item \{ min-height: var\(--menu-row-touch\)/);
  });
});
