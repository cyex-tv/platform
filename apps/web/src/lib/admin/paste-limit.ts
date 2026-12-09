// A field with a maxlength cuts what is pasted past it without a word. This says how much it will
// cut, so the admin frame can tell the person while they are still on the field.

type Field = Pick<HTMLInputElement | HTMLTextAreaElement, 'value' | 'maxLength' | 'selectionStart' | 'selectionEnd'>;

/** How many characters of `pasted` the field will drop (0 when it all fits or the field has no limit). */
export function cutByLimit(field: Field, pasted: string): number {
  const max = field.maxLength;
  if (!(max >= 0) || !pasted) return 0;
  const from = field.selectionStart ?? field.value.length;
  const to = field.selectionEnd ?? from;
  const room = max - (field.value.length - (to - from));
  return Math.max(0, pasted.length - Math.max(0, room));
}
