// The emote page's chat preview: a line of chat whose message the pencil makes editable in place,
// the emote a locked token in it.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import EmoteChatLine from './EmoteChatLine.svelte';
import { NO_LOOK } from '$lib/cosmetics/store.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const line = () =>
  render(EmoteChatLine, { sender: 'nora_byte', senderLook: NO_LOOK, emoteName: 'fernYawn', src: 'https://cdn/2x.webp', alt: 'fernYawn', width: 64, height: 64 });
const box = (c: HTMLElement) => c.querySelector('.msg') as HTMLElement;
const token = (c: HTMLElement) => c.querySelector('[data-token]') as HTMLElement;
const edit = async () => {
  await fireEvent.click(screen.getByRole('button', { name: 'Edit message' }));
  await tick();
};
const select = (a: Node, ao: number, b: Node, bo: number) => {
  const r = document.createRange();
  r.setStart(a, ao);
  r.setEnd(b, bo);
  const s = document.getSelection()!;
  s.removeAllRanges();
  s.addRange(r);
};
const type = (c: HTMLElement, node: Node, text: string) => {
  (node as Text).data = text;
  box(c).dispatchEvent(new Event('input', { bubbles: true }));
};
const DEFAULT = 'run it back ';

describe('the chat preview line', () => {
  it('shows the sender and the default message with the emote in it, and no second input row', () => {
    const { container } = line();
    expect(container.textContent).toContain('How it looks in chat:');
    expect(container.textContent).toContain('nora_byte');
    expect(box(container).textContent).toBe(DEFAULT);
    expect(screen.getByRole('img', { name: 'fernYawn' })).toBeTruthy();
    expect(container.querySelector('input')).toBeNull();
    expect(container.querySelector('.say')).toBeNull();
    expect(screen.queryByRole('textbox')).toBeNull();
  });

  it('the pencil makes the message an editable textbox with the emote locked, the check ends it', async () => {
    const { container } = line();
    await edit();
    const tb = screen.getByRole('textbox', { name: 'Chat preview message' });
    expect(tb.getAttribute('contenteditable')).toMatch(/true|plaintext-only/);
    expect(tb.getAttribute('aria-multiline')).toBe('false');
    expect(token(container).getAttribute('contenteditable')).toBe('false');
    expect(screen.queryByRole('button', { name: 'Edit message' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Done editing' }));
    await tick();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Edit message' }));
  });

  it('Backspace right after the emote, and Delete right before it, step over it and keep it', async () => {
    const { container } = line();
    await edit();
    select(token(container).nextSibling!, 0, token(container).nextSibling!, 0);
    const back = new KeyboardEvent('keydown', { key: 'Backspace', bubbles: true, cancelable: true });
    box(container).dispatchEvent(back);
    expect(back.defaultPrevented).toBe(true);
    expect(document.getSelection()!.getRangeAt(0).endContainer).toBe(token(container).previousSibling);
    const del = new KeyboardEvent('keydown', { key: 'Delete', bubbles: true, cancelable: true });
    box(container).dispatchEvent(del);
    expect(del.defaultPrevented).toBe(true);
    expect(token(container)).toBeTruthy();
    expect(box(container).textContent).toBe(DEFAULT);
  });

  it('deleting a selection that covers everything removes the text and keeps the emote', async () => {
    const { container } = line();
    await edit();
    const t = token(container);
    select(t.previousSibling!, 0, t.nextSibling!, t.nextSibling!.textContent!.length);
    const ev = new InputEvent('beforeinput', { inputType: 'deleteContentBackward', bubbles: true, cancelable: true });
    box(container).dispatchEvent(ev);
    await tick();
    expect(ev.defaultPrevented).toBe(true);
    expect(container.querySelectorAll('[data-token]')).toHaveLength(1);
    expect(box(container).textContent).toBe('');
  });

  it('typing over a selection that covers the emote keeps the emote', async () => {
    const { container } = line();
    await edit();
    const t = token(container);
    type(container, t.nextSibling!, ' again please');
    select(t.previousSibling!, 4, t.nextSibling!, 6);
    box(container).dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertText', data: 'X', bubbles: true, cancelable: true }));
    await tick();
    expect(container.querySelectorAll('[data-token]')).toHaveLength(1);
    expect(box(container).textContent).toBe('run X please');
  });

  it('puts the emote back when the browser removed it', async () => {
    const { container } = line();
    await edit();
    token(container).remove();
    box(container).dispatchEvent(new Event('input', { bubbles: true }));
    await tick();
    expect(container.querySelectorAll('[data-token]')).toHaveLength(1);
    expect(box(container).textContent).toBe(DEFAULT);
  });

  it('paste inserts plain text on one line', async () => {
    const { container } = line();
    await edit();
    select(token(container).previousSibling!, 0, token(container).previousSibling!, 0);
    const ev = new Event('paste', { bubbles: true, cancelable: true }) as unknown as ClipboardEvent;
    Object.defineProperty(ev, 'clipboardData', { value: { getData: (t: string) => (t === 'text/plain' ? 'a\nb' : '<b>x</b>') } });
    box(container).dispatchEvent(ev);
    await tick();
    expect(ev.defaultPrevented).toBe(true);
    expect(box(container).textContent).toBe('a brun it back ');
    expect(box(container).querySelector('b')).toBeNull();
  });

  it('Enter keeps the text and returns focus to the pencil', async () => {
    const { container } = line();
    await edit();
    type(container, token(container).previousSibling!, 'hello ');
    await fireEvent.keyDown(box(container), { key: 'Enter' });
    await tick();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(box(container).textContent).toBe('hello ');
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Edit message' }));
  });

  it('Esc puts the text back as it was before this edit', async () => {
    const { container } = line();
    await edit();
    type(container, token(container).previousSibling!, 'changed ');
    await fireEvent.keyDown(box(container), { key: 'Escape' });
    await tick();
    expect(box(container).textContent).toBe(DEFAULT);
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Edit message' }));
  });

  it('keeps no more than 200 characters in all, the emote name counted', async () => {
    const { container } = line();
    await edit();
    type(container, token(container).previousSibling!, 'x'.repeat(300));
    await tick();
    expect(box(container).textContent!.length - 0).toBeLessThanOrEqual(200 - 'fernYawn'.length);
  });

  it('offers the way back to the example only when the message differs', async () => {
    const { container } = line();
    expect(screen.queryByRole('button', { name: 'Back to the example' })).toBeNull();
    await edit();
    type(container, token(container).nextSibling!, ' not that');
    await fireEvent.keyDown(box(container), { key: 'Enter' });
    await tick();
    expect(box(container).textContent).toBe('run it back  not that');
    await fireEvent.click(screen.getByRole('button', { name: 'Back to the example' }));
    await tick();
    expect(box(container).textContent).toBe(DEFAULT);
    expect(screen.queryByRole('button', { name: 'Back to the example' })).toBeNull();
  });
});
