// The anonymous daily visitor count (ADR 0072): one beacon per page load of the website, with no
// cookie, no body and nothing about the page. The API counts a visitor once a day from a hash of
// the address and user agent whose salt it throws away with the day, and keeps only the total.
// Automated browsers (`navigator.webdriver`: tests, crawlers driving Chrome) don't send it.
import { apiUrl } from '$lib/api';

let sent = false;

/** Sends the beacon once for this page load; later client-side navigations send nothing. */
export function countVisit(send: typeof fetch = fetch): void {
  if (sent || typeof navigator === 'undefined' || navigator.webdriver) return;
  sent = true;
  send(`${apiUrl()}/v1/visit`, { method: 'POST', credentials: 'omit', keepalive: true, cache: 'no-store' }).catch(() => {
    /* not counted: nothing to tell anyone */
  });
}
