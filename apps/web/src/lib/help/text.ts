// The small markup help articles are written in: paragraphs split by blank lines, a block whose
// lines all start with `1. ` or `- ` is a list, and inside a line [links](/path) and `code`.
import { paragraphs, type Segment } from '$lib/docs/example';

export type Block = { kind: 'p'; line: Segment[] } | { kind: 'ol' | 'ul'; items: Segment[][] };

const line = (text: string): Segment[] => paragraphs(text)[0] ?? [];

export function blocks(text: string): Block[] {
  return text
    .split(/\n\s*\n/)
    .map((b) => b.split('\n').map((l) => l.trim()).filter(Boolean))
    .filter((lines) => lines.length)
    .map((lines): Block => {
      if (lines.every((l) => /^\d+\. /.test(l))) return { kind: 'ol', items: lines.map((l) => line(l.replace(/^\d+\. /, ''))) };
      if (lines.every((l) => l.startsWith('- '))) return { kind: 'ul', items: lines.map((l) => line(l.slice(2))) };
      return { kind: 'p', line: line(lines.join(' ')) };
    });
}

export const lines = (body: Block[]): Segment[][] => body.flatMap((b) => (b.kind === 'p' ? [b.line] : b.items));

/** A body as plain text: what the search looks in and the page's description starts with. */
export const plain = (body: Block[]): string => lines(body).map((l) => l.map((s) => s.text).join('')).join(' ');
