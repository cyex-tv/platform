import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import type { StudioPaint } from './format';
import Preview from './ui/Preview.svelte';

const paint = { kind: 'IMAGE', name: 'mango', color: '#FF1493', shadows: [], repeat: false } as unknown as StudioPaint;

describe('the full paint', () => {
  it('has the shape of the picture, and the empty one before there is a picture', async () => {
    const { container, rerender } = render(Preview, { paint, imageUrl: null, name: '', onname: () => {} });
    const box = container.querySelector<HTMLElement>('.ps-full-box')!;
    expect(box.style.getPropertyValue('--shape')).toBe('');

    await rerender({ paint, imageUrl: 'blob:mango', name: '', onname: () => {} });
    const img = screen.getByAltText('The whole paint');
    Object.defineProperties(img, { naturalWidth: { value: 1920 }, naturalHeight: { value: 640 } });
    await fireEvent.load(img);
    expect(box.style.getPropertyValue('--shape')).toBe('3');
    screen.getByText('1920 × 640 px');

    await rerender({ paint, imageUrl: null, name: '', onname: () => {} });
    expect(box.style.getPropertyValue('--shape')).toBe('');
  });
});
