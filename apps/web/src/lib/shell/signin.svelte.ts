// Signing in is a pop-up over the page you're on (SignInDialog in the root layout), not a page of
// its own: every link to /signin opens it instead, with the link's `back` (or this page) as where
// you come back to. /signin itself stays for what can't open a pop-up: the signed-in pages'
// redirect, a link opened in a new tab, a page without script.

export const signin = $state({ open: false, back: '/' });

export function openSignIn(back: string) {
  signin.back = back;
  signin.open = true;
}

type ClickLike = { defaultPrevented: boolean; button: number; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean };
type LinkLike = { href: string; target: string; hasAttribute(name: string): boolean };

/** Where a click on this link should come back to after signing in, when it opens the pop-up; else null. */
export function signInBack(e: ClickLike, link: LinkLike, here: URL): string | null {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return null;
  if ((link.target && link.target !== '_self') || link.hasAttribute('download')) return null;
  if (here.pathname === '/signin') return null; // the page already shows the choices
  let to: URL;
  try {
    to = new URL(link.href, here);
  } catch {
    return null;
  }
  if (to.origin !== here.origin || to.pathname.replace(/\/$/, '') !== '/signin') return null;
  return to.searchParams.get('back') || here.pathname + here.search;
}
