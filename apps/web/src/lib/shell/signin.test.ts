import { describe, expect, it } from 'vitest';
import { openSignIn, signin, signInBack } from './signin.svelte';

const click = (o: Partial<MouseEvent> = {}) => ({ defaultPrevented: false, button: 0, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...o });
const link = (href: string, target = '', download = false) => ({ href, target, hasAttribute: (n: string) => n === 'download' && download });
const at = (p: string) => new URL(p, 'https://cyex.tv');

describe('sign-in links open the pop-up', () => {
  it('comes back to the link’s back, or to this page', () => {
    expect(signInBack(click(), link('https://cyex.tv/signin?back=%2Fshop%3Fitem%3D1'), at('/search'))).toBe('/shop?item=1');
    expect(signInBack(click(), link('/signin'), at('/sets/1?tab=a'))).toBe('/sets/1?tab=a');
    expect(signInBack(click(), link('/signin/'), at('/'))).toBe('/');
  });

  it('leaves other links, new tabs, modified clicks and the sign-in page itself alone', () => {
    expect(signInBack(click(), link('/search'), at('/'))).toBeNull();
    expect(signInBack(click(), link('https://other.example/signin'), at('/'))).toBeNull();
    expect(signInBack(click({ ctrlKey: true }), link('/signin'), at('/'))).toBeNull();
    expect(signInBack(click({ button: 1 }), link('/signin'), at('/'))).toBeNull();
    expect(signInBack(click({ defaultPrevented: true }), link('/signin'), at('/'))).toBeNull();
    expect(signInBack(click(), link('/signin', '_blank'), at('/'))).toBeNull();
    expect(signInBack(click(), link('/signin'), at('/signin?back=%2Fme'))).toBeNull();
  });

  it('openSignIn sets where to come back to', () => {
    openSignIn('/redeem');
    expect(signin).toEqual({ open: true, back: '/redeem' });
  });
});
