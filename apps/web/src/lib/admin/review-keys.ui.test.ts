// The queue's keys never fire while typing: what counts as typing, checked against real elements.
import { describe, expect, it } from 'vitest';
import { TYPING } from './review-keys';

describe('the review queue keys', () => {
  it('stays out of fields, menus and choice groups', () => {
    document.body.innerHTML = '<input id="i"><textarea id="t"></textarea><select id="s"></select><div role="radiogroup"><button id="r"></button></div><div role="menu"><button role="menuitem" id="m"></button></div><button id="b"></button><div contenteditable id="c"></div><div role="dialog"><button id="p"></button></div>';
    for (const id of ['i', 't', 's', 'r', 'm', 'c', 'p']) expect(document.getElementById(id)!.closest(TYPING), id).not.toBeNull();
    expect(document.getElementById('b')!.closest(TYPING)).toBeNull();
  });
});
