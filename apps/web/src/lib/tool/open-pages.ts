// Which of the account pages (routes/(tool)) also open signed out. Only the subscription page does: it
// shows what a subscription gives and how to get one. Coming back from a payment, or to give a gift,
// it needs the account after all, so those addresses still ask to sign in first.
const NEEDS_ACCOUNT = ['checkout', 'moved', 'gift', 'give', 'campaign'];

export function openSignedOut(url: URL): boolean {
  return url.pathname.replace(/\/+$/, '') === '/me/subscription' && !NEEDS_ACCOUNT.some((k) => url.searchParams.has(k));
}
