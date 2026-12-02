// Every menu, picker and dropdown takes its row height, side padding and text size from the menu
// tokens in tokens.css, so one can't grow bulky again on its own. This reads the components' own
// styles: a row sized with a literal instead of the token fails here.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
const style = (path: string) => read(path).split('<style>')[1] ?? '';
/** The declarations of the first rule whose selector list is exactly `selector`. */
function rule(css: string, selector: string): string {
  const at = css.search(new RegExp(`(^|[}\\n])\\s*${selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{`));
  if (at < 0) return '';
  const open = css.indexOf('{', at);
  return css.slice(open + 1, css.indexOf('}', open));
}

const MENUS: { file: string; row: string; height: string }[] = [
  { file: './components/browse/TileMenu.svelte', row: '.item', height: '--menu-row' },
  { file: './shell/AccountLinks.svelte', row: '.acct', height: '--menu-row-nav' },
  { file: './home/ExtensionMenu.svelte', row: 'a', height: '--menu-row' },
  { file: './components/emote/EmoteDownload.svelte', row: '.opt, .back', height: '--menu-row' },
  { file: './admin/ActionPicker.svelte', row: '.opt', height: '--menu-row' },
  { file: './tool/SetScopePicker.svelte', row: '.row', height: '--menu-row' },
  { file: './components/UserFilter.svelte', row: '.opt', height: '--menu-row-art' },
  { file: './shell/HeaderSearch.svelte', row: '.row', height: '--menu-row-art' },
];

describe('menu density', () => {
  it('the tokens are the reference: 28px rows of 13px text, 8px sides, 4px around', () => {
    const tokens = read('../tokens.css');
    for (const [name, value] of [['--menu-row', '28px'], ['--menu-row-nav', '30px'], ['--menu-row-art', '36px'], ['--menu-row-touch', '44px'], ['--menu-row-pad', '8px'], ['--menu-pad', '4px'], ['--menu-text', 'var(--t-fine)']]) {
      expect(tokens, name).toMatch(new RegExp(`${name}:\\s*${value.replace(/[()]/g, '\\$&')};`));
    }
  });

  it.each(MENUS)('$file sizes its rows from the token', ({ file, row, height }) => {
    const css = style(file);
    const decl = rule(css, row);
    expect(decl, `${file}: no rule for ${row}`).not.toBe('');
    expect(decl).toContain(`var(${height})`);
    // No row is given a fixed height in px outside the touch query.
    expect(decl).not.toMatch(/min-height:\s*\d+px/);
  });

  it('finger sizes sit behind the coarse-pointer query, never a width', () => {
    for (const { file } of MENUS) {
      const css = style(file);
      for (const m of css.matchAll(/@media\s*\(max-width:[^{]+\{([\s\S]*?\})\s*\}/g)) {
        expect(m[1], `${file}: a row height inside a width query`).not.toMatch(/\.(opt|row|item)\b[^{]*\{[^}]*min-height/);
      }
    }
  });
});
