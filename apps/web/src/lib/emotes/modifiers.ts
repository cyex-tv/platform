// Emote modifiers (`KEKW+w+f`): an emote name, then one to three short codes each after a `+`,
// change how the emote is drawn. The same rules as the API's `crates/shared/src/modifiers.rs`
// (the API serves the table as `emoteModifiers`; this copy is the fallback). How each one looks is
// in modifiers.css; ModifiedText.svelte draws a line of text with them.

export type Modifier = { code: string; name: string; moving: boolean };
export type ModifierMode = 'ALL' | 'STILL' | 'OFF';

/** Codes one emote takes at most; more and the word stays plain text. */
export const MAX_CODES = 3;
/** Modified emotes one message shows at most; past that they show as normal emotes. */
export const MAX_PER_MESSAGE = 8;

/** Every modifier, in the order they are listed to people. */
export const MODIFIERS: readonly Modifier[] = [
  { code: 'w', name: 'Wide', moving: false },
  { code: 't', name: 'Tall', moving: false },
  { code: 'f', name: 'Flip', moving: false },
  { code: 'fv', name: 'Flip vertically', moving: false },
  { code: 'sm', name: 'Small', moving: false },
  { code: 'g', name: 'Ghost', moving: false },
  { code: 'o', name: 'Over', moving: false },
  { code: 's', name: 'Spin', moving: true },
  { code: 'sh', name: 'Shake', moving: true },
  { code: 'rb', name: 'Rainbow', moving: true },
];

/** What each one does, in a few words (the help page's table). */
export const EFFECTS: Record<string, string> = {
  w: 'Twice as wide',
  t: 'Taller, the line makes room',
  f: 'Mirrored left to right',
  fv: 'Upside down',
  sm: 'Smaller',
  g: 'Half see-through',
  o: 'On top of the emote before it',
  s: 'Turns round',
  sh: 'Shakes',
  rb: 'Cycles through colours',
};

/**
 * A chat word split into its base name and modifiers: `KEKW+w+f` is `{ base: 'KEKW', mods: [Wide,
 * Flip] }`. `null` (plain text) when there is no `+`, the base or a code is empty (`+w`, `KEKW+`,
 * `a++w`), a code is unknown or in the wrong case, the word has a space, or more than
 * {@link MAX_CODES} different codes remain. A repeated code counts once. Whether the base is an
 * emote in that chat is the caller's check.
 */
export function parseToken(token: string, table: readonly Modifier[] = MODIFIERS): { base: string; mods: Modifier[] } | null {
  if (/\s/.test(token)) return null;
  const at = token.indexOf('+');
  if (at <= 0) return null;
  const mods: Modifier[] = [];
  for (const code of token.slice(at + 1).split('+')) {
    const m = table.find((x) => x.code === code);
    if (!m) return null;
    if (!mods.includes(m)) mods.push(m);
  }
  return mods.length <= MAX_CODES ? { base: token.slice(0, at), mods } : null;
}

/** Whether a chat with this setting shows `m`; moving ones also stop under reduced motion. */
export function shows(m: Modifier, mode: ModifierMode = 'ALL', reducedMotion = false): boolean {
  if (mode === 'OFF') return false;
  return !m.moving || (mode === 'ALL' && !reducedMotion);
}

/** The names for a modified emote's tooltip line: "Wide, Flip". */
export const namesOf = (mods: readonly Modifier[]) => mods.map((m) => m.name).join(', ');

/** The class names modifiers.css draws `mods` with (`mod-w mod-f`). */
export const classesOf = (mods: readonly Modifier[]) => mods.map((m) => `mod-${m.code}`).join(' ');

export type Token<E> =
  | { kind: 'text'; text: string }
  | { kind: 'emote'; name: string; base: string; emote: E; mods: Modifier[]; names: string; over: { emote: E; name: string; base: string; mods: Modifier[]; names: string }[] };

/**
 * A message as text and emotes, with modifiers applied by the rules: a word is an emote when
 * `find` knows it (as it is, or its base before a `+` when every code is known and the setting
 * allows it); at most {@link MAX_PER_MESSAGE} modified emotes, the rest show plain; `o` (Over)
 * stacks on the emote before it, and without one it is a plain emote. Modifiers the setting or
 * reduced motion leaves off are dropped, the rest still apply.
 */
export function tokenize<E>(
  text: string,
  find: (name: string) => E | undefined,
  { mode = 'ALL', reducedMotion = false, table = MODIFIERS }: { mode?: ModifierMode; reducedMotion?: boolean; table?: readonly Modifier[] } = {},
): Token<E>[] {
  const out: Token<E>[] = [];
  let modified = 0;
  let last: Extract<Token<E>, { kind: 'emote' }> | null = null;
  const pushText = (t: string) => {
    const prev = out[out.length - 1];
    if (prev?.kind === 'text') prev.text += t;
    else out.push({ kind: 'text', text: t });
  };
  for (const part of text.split(/(\s+)/)) {
    if (!part) continue;
    if (/^\s+$/.test(part)) {
      pushText(part);
      continue;
    }
    const plain = find(part);
    if (plain !== undefined) {
      last = { kind: 'emote', name: part, base: part, emote: plain, mods: [], names: '', over: [] };
      out.push(last);
      continue;
    }
    const parsed = mode === 'OFF' ? null : parseToken(part, table);
    const base = parsed ? find(parsed.base) : undefined;
    if (!parsed || base === undefined) {
      last = null;
      pushText(part);
      continue;
    }
    const mods = modified < MAX_PER_MESSAGE ? parsed.mods.filter((m) => shows(m, mode, reducedMotion)) : [];
    if (mods.length) modified++;
    const over = mods.some((m) => m.code === 'o');
    const rest = mods.filter((m) => m.code !== 'o');
    if (over && last) {
      // Drop the space between the emote and its overlay.
      const prev = out[out.length - 1];
      if (prev !== last && prev?.kind === 'text' && !prev.text.trim()) out.pop();
      last.over.push({ emote: base, name: part, base: parsed.base, mods: rest, names: namesOf(mods) });
      continue;
    }
    last = { kind: 'emote', name: part, base: parsed.base, emote: base, mods: rest, names: namesOf(mods), over: [] };
    out.push(last);
  }
  return out;
}
