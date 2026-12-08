// A price as staff type it into the shop item form: the shop's own forms (`4,99`, `4.99`, `1000`)
// and the grouped shape the form's hint shows (`1.000,00`).
import { centsFrom } from '$lib/shop/shop';

const GROUPED = /^\d{1,3}(\.\d{3})+,\d{1,2}$/;

/** The price in cents, or null when the text isn't one. */
export function priceCents(text: string): number | null {
  const t = text.trim().replace(/\s/g, '');
  return centsFrom(GROUPED.test(t) ? t.replace(/\./g, '') : t);
}
