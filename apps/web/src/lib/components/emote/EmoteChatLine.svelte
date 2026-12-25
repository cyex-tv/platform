<script lang="ts">
  // One line of chat with the emote in it, at chat size, sent by someone (you, or a made-up
  // viewer). The message is the reader's to change: the pencil makes it editable in place. The
  // emote is a locked token in the middle (never typed over or deleted, Backspace and Delete
  // step over it), so the model is two strings: the text before it and the text after it. Enter
  // or the check keeps the change, Esc puts the text back as it was before the edit. Leaving the
  // line keeps the change too.
  //
  // While editing, the browser owns the text: the editable box is a separate element that Svelte
  // renders empty and this fills by hand (`paint`), since text the browser typed into nodes Svelte
  // also drew would be left behind on the next draw. Typing changes the DOM and `draft` follows it
  // on each input. Anything the browser would get wrong (deleting across the emote, drops, a lost
  // token) is done on the model and the box painted again.
  import { tick } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Look } from '$lib/cosmetics/store.svelte';
  import { applyEdit, clampMessage, sameMessage, sanitize, splitDefault, textRoom, type ChatMessage } from './chat-line';
  import { chatDefault } from './emote-page';

  type Props = {
    sender: string;
    senderLook: Look;
    emoteName: string;
    src: string;
    alt: string;
    width: number;
    height: number;
  };
  let { sender, senderLook, emoteName, src, alt, width, height }: Props = $props();

  const room = $derived(textRoom(emoteName));
  const example = $derived(splitDefault(chatDefault(emoteName), emoteName));
  // svelte-ignore state_referenced_locally
  let msg = $state<ChatMessage>(example);
  let editing = $state(false);
  let mode = $state<'true' | 'plaintext-only'>('true');
  // svelte-ignore state_referenced_locally
  let saved: ChatMessage = msg;
  // svelte-ignore state_referenced_locally
  let draft: ChatMessage = msg;
  let root: HTMLElement | undefined = $state();
  let box: HTMLElement | undefined = $state();
  let pencil: HTMLButtonElement | undefined = $state();

  const isToken = (n: Node): n is HTMLElement => n.nodeType === 1 && (n as HTMLElement).dataset.token !== undefined;
  const size = (n: Node) => (isToken(n) ? 1 : (n.textContent?.length ?? 0));

  /** The text around the emote as the DOM has it now; null when the emote isn't there once. */
  function read(): ChatMessage | null {
    if (!box) return null;
    let before = '';
    let after = '';
    let seen = 0;
    for (const n of Array.from(box.childNodes)) {
      if (isToken(n)) seen++;
      else if (seen) after += n.textContent ?? '';
      else before += n.textContent ?? '';
    }
    return seen === 1 ? { before: sanitize(before, 1e6), after: sanitize(after, 1e6) } : null;
  }

  /** A DOM position as a character count, the emote being one character. */
  function pos(node: Node, offset: number): number {
    if (!box) return 0;
    const kids = Array.from(box.childNodes);
    let p = 0;
    if (node === box) {
      for (const c of kids.slice(0, offset)) p += size(c);
      return p;
    }
    for (const c of kids) {
      if (c === node || c.contains(node)) return p + (isToken(c) ? 0 : Math.min(c === node ? offset : size(c), size(c)));
      p += size(c);
    }
    return p;
  }

  /** The selection inside the message, or null when it is somewhere else. */
  function selection(): { start: number; end: number } | null {
    const sel = document.getSelection();
    if (!box || !sel || !sel.rangeCount || !box.contains(sel.anchorNode)) return null;
    const r = sel.getRangeAt(0);
    return { start: pos(r.startContainer, r.startOffset), end: pos(r.endContainer, r.endOffset) };
  }

  function setCaret(p: number) {
    const sel = document.getSelection();
    if (!box || !sel) return;
    const r = document.createRange();
    let left = p;
    let placed = false;
    for (const c of Array.from(box.childNodes)) {
      if (isToken(c)) {
        if (left <= 0) r.setStartBefore(c);
        else {
          left -= 1;
          continue;
        }
      } else if (left <= size(c)) r.setStart(c, left);
      else {
        left -= size(c);
        continue;
      }
      placed = true;
      break;
    }
    if (!placed) r.selectNodeContents(box);
    r.collapse(placed);
    sel.removeAllRanges();
    sel.addRange(r);
  }

  /** The emote as a locked token (built by hand: it goes into the editable box). */
  function tokenNode(): HTMLElement {
    const t = document.createElement('span');
    t.className = 'token';
    t.dataset.token = '';
    t.setAttribute('contenteditable', 'false');
    const img = document.createElement('img');
    img.className = 'inline';
    img.src = src;
    img.alt = alt;
    img.width = width;
    img.height = height;
    img.draggable = false;
    img.style.aspectRatio = `${width} / ${height}`;
    t.append(img);
    return t;
  }

  /** Fills the editable box with `m`: text, the emote, text. */
  function paint(m: ChatMessage) {
    box?.replaceChildren(document.createTextNode(m.before), tokenNode(), document.createTextNode(m.after));
  }

  /** Draws the box again from `m`, the caret at `caret`. */
  function redraw(m: ChatMessage, caret: number) {
    draft = m;
    msg = m;
    if (editing) {
      paint(m);
      setCaret(caret);
    }
  }

  async function begin() {
    saved = msg;
    draft = msg;
    mode = supportsPlaintext() ? 'plaintext-only' : 'true';
    editing = true;
    await tick();
    paint(msg);
    box?.focus();
    setCaret(msg.before.length + 1 + msg.after.length);
  }

  async function finish(keep: boolean) {
    if (!editing) return;
    const m = keep ? clampMessage(read() ?? draft, room) : saved;
    editing = false;
    msg = m;
    draft = m;
    await tick();
    pencil?.focus();
  }

  function supportsPlaintext() {
    try {
      const d = document.createElement('div');
      d.contentEditable = 'plaintext-only';
      return d.contentEditable === 'plaintext-only';
    } catch {
      return false;
    }
  }

  /** Backspace/Delete right next to the emote: the caret steps over it and nothing is deleted. */
  function stepOver(back: boolean): boolean {
    const s = selection();
    const b = draft.before.length;
    if (!s || s.start !== s.end) return false;
    if (back && s.start === b + 1) setCaret(b);
    else if (!back && s.start === b) setCaret(b + 1);
    else return false;
    return true;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void finish(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      void finish(false);
    } else if ((e.key === 'Backspace' || e.key === 'Delete') && stepOver(e.key === 'Backspace')) {
      e.preventDefault();
    }
  }

  function onbeforeinput(e: InputEvent) {
    const t = e.inputType;
    if (t === 'insertParagraph' || t === 'insertLineBreak') {
      e.preventDefault();
      void finish(true);
      return;
    }
    const s = selection();
    if (!s) return;
    const b = draft.before.length;
    const full = draft.before.length + draft.after.length >= room;
    if (t.startsWith('delete')) {
      if (s.start === s.end) {
        if (stepOver(t.endsWith('Backward'))) e.preventDefault();
        return;
      }
      e.preventDefault();
      const r = applyEdit(draft, s.start, s.end, '', room);
      void redraw(r.message, r.caret);
    } else if (t === 'insertFromDrop') {
      e.preventDefault();
    } else if (t === 'insertText') {
      if (s.start <= b && s.end > b) {
        e.preventDefault();
        const r = applyEdit(draft, s.start, s.end, e.data ?? '', room);
        void redraw(r.message, r.caret);
      } else if (full && s.start === s.end) e.preventDefault();
    }
  }

  function onpaste(e: ClipboardEvent) {
    e.preventDefault();
    const s = selection();
    if (!s) return;
    const r = applyEdit(draft, s.start, s.end, e.clipboardData?.getData('text/plain') ?? '', room);
    void redraw(r.message, r.caret);
  }

  /** After any typing: follow the DOM, or put it right when the browser broke the line. */
  function oninput(e: Event) {
    if ((e as InputEvent).isComposing) return;
    const m = read();
    const s = selection();
    const clean = box ? Array.from(box.childNodes).every((n) => n.nodeType === 3 || isToken(n)) : false;
    if (m && clean && m.before.length + m.after.length <= room) {
      draft = m;
      return;
    }
    const fixed = clampMessage(m ?? draft, room);
    void redraw(fixed, Math.min(s?.end ?? 0, fixed.before.length + 1 + fixed.after.length));
  }

  function onfocusout(e: FocusEvent) {
    // The pencil and the check swap places as editing starts and ends: the one taken out of the
    // page loses focus (Chrome says so), which isn't leaving the line.
    // Chrome reports that loss as a focusout before the button is gone, so wait a moment and
    // look where the focus is then.
    if (e.target instanceof Node && !e.target.isConnected) return;
    if (!editing || (e.relatedTarget instanceof Node && root?.contains(e.relatedTarget))) return;
    setTimeout(() => {
      if (editing && !root?.contains(document.activeElement)) void finish(true);
    }, 0);
  }

  // Keep the box focused while a tool button is pressed, so pressing it isn't leaving the line.
  function keepFocus(e: MouseEvent) {
    if (editing) e.preventDefault();
  }

  function reset() {
    void redraw(example, 0);
  }

  const changed = $derived(!sameMessage(msg, example));
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="chat" bind:this={root} {onfocusout}>
  <p class="chatline" aria-live="off">
    <span class="sr-only">How it looks in chat: </span><span class="viewer"
      >{#if senderLook.paint || senderLook.badge || senderLook.fontId}<PaintedName name={sender} paint={senderLook.paint} font={senderLook.fontId} badge={senderLook.badge} badgeSize={16} />{:else}<bdi>{sender}</bdi
        >{/if}</span
    >{#if editing}<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions --><span
        class="msg"
        bind:this={box}
        contenteditable={mode}
        role="textbox"
        aria-label="Chat preview message"
        aria-multiline="false"
        tabindex="0"
        spellcheck="false"
        {onkeydown}
        {onbeforeinput}
        {onpaste}
        {oninput}
        oncompositionend={oninput}
      ></span
      >{:else}<span class="msg"
        >{msg.before}<span class="token" data-token contenteditable="false"
          ><img class="inline" {src} {alt} {width} {height} draggable="false" style:aspect-ratio="{width} / {height}" /></span
        >{msg.after}</span
      >{/if}
    ><!-- svelte-ignore a11y_no_static_element_interactions --><span class="tools" onmousedown={keepFocus}>
      {#if changed && !editing}
        <button type="button" class="tool" title="Back to the example" aria-label="Back to the example" onclick={reset}><Icon name="x" size={14} /></button>
      {/if}
      {#if editing}
        <button type="button" class="tool on" title="Done editing" aria-label="Done editing" onclick={() => finish(true)}><Icon name="check" size={14} /></button>
      {:else}
        <button type="button" class="tool" title="Edit message" aria-label="Edit message" bind:this={pencil} onclick={begin}><Icon name="pencil" size={14} /></button>
      {/if}
    </span>
  </p>
</div>

<style>
  /* One line of chat with the emote at chat size (28px tall). */
  .chat { border: 1px solid var(--border); border-radius: var(--radius-card); }
  .chatline { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; min-height: 50px; margin: 0; padding: 10px 14px;
    font-size: var(--t-small); color: var(--text); overflow-wrap: anywhere; min-width: 0; }
  .viewer { display: inline-flex; align-items: center; font-weight: 700; color: var(--accent-text); min-width: 0; }
  .viewer::after { content: ':'; color: var(--muted); font-weight: 400; }
  .msg { flex: 1 1 8rem; min-width: 0; white-space: pre-wrap; line-height: 28px; border-radius: var(--radius); caret-color: var(--text); }
  .msg:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .msg :global(.token) { display: inline-block; vertical-align: middle; line-height: 0; user-select: none; -webkit-user-select: none; }
  .msg :global(.inline) { display: block; height: 28px; width: auto; }
  .tools { display: inline-flex; align-items: center; gap: 2px; margin-left: auto; flex: none; }
  .tool { display: inline-grid; place-items: center; width: var(--ctl-s); height: var(--ctl-s); padding: 0; border: 0; border-radius: var(--radius-btn);
    background: none; color: var(--muted); cursor: pointer; }
  .tool.on { color: var(--text); }
  .tool:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .tool:active { opacity: .6; transition: none; }
  @media (hover: hover) { .tool:hover { background: var(--surface-hover); color: var(--text); } }
  :global(html[data-input='touch']) .msg { font-size: 16px; }
  :global(html[data-input='touch']) .tool { width: 44px; height: 44px; }
  :global(html[data-input='touch']) .chatline { padding-block: 3px; }
</style>
