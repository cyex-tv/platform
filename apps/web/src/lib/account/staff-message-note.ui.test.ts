// A staff message in the inbox: title, text with its line breaks and who it is from; a payload
// that is broken still reads, and nothing in it becomes markup.
import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe as group, expect, it, vi } from 'vitest';
import NotificationRow from './NotificationRow.svelte';
import { describe } from './notifications';
import { fromNote } from '$lib/shell/staff-messages.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
afterEach(() => cleanup());

const note = (payload: string) => ({ id: 'n1', kind: 'staff.message', payload, createdAt: '2026-12-30T10:00:00Z', read: false });

group('a staff message in the inbox', () => {
  it('shows title, text and sender as text, with a warning icon for a warning', () => {
    const n = note(JSON.stringify({ title: '<b>Hi</b>', text: 'One\n<script>x</script>', tone: 'warning', from_id: '1', from_name: 'quietoak' }));
    for (const variant of ['row', 'detail'] as const) {
      const { container } = render(NotificationRow, { note: n, variant });
      expect(container.querySelector('.subject')!.textContent).toBe('<b>Hi</b>');
      expect(container.querySelector('.said')!.textContent).toBe('One\n<script>x</script>');
      expect(container.querySelector('.from')!.textContent).toBe('From quietoak');
      expect(container.querySelector('script')).toBeNull();
      cleanup();
    }
    expect(describe('staff.message', n.payload).icon).toBe('flag');
    expect(fromNote(n)).toMatchObject({ tone: 'WARNING', senderName: 'quietoak', open: [] });
  });

  it('never throws on a broken payload', () => {
    for (const p of ['', 'nope', '[]', 'null', '{"title":5,"text":{},"tone":7,"from_name":[]}']) {
      const line = describe('staff.message', p);
      expect(line.message).toEqual({ tone: 'INFO', title: 'A message from cyex.tv staff', text: '', from: null });
      expect(line.icon).toBe('message-square');
      const { container } = render(NotificationRow, { note: note(p) });
      expect(container.querySelector('.from')!.textContent).toBe('From cyex.tv');
      cleanup();
    }
    expect(fromNote({ ...note('{}'), kind: 'site.announcement' })).toBeNull();
  });
});
