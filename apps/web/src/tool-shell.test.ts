import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import AdminShell from '$lib/admin/shell/AdminShell.svelte';
import ToolSkeleton from '$lib/tool/ToolSkeleton.svelte';

const child = createRawSnippet(() => ({ render: () => '<p>page</p>' }));

describe('the signed-in pages render their shell on the server', () => {
  const flags = readFileSync(join(__dirname, 'routes', '(tool)', '+layout.ts'), 'utf8');

  it('turns server rendering on and never prerenders', () => {
    expect(flags).not.toMatch(/^export const ssr = false/m);
    expect(flags).toMatch(/^export const prerender = false;?\s*$/m);
    expect(flags).not.toMatch(/prerender = true/);
  });

  it('draws a skeleton of the page head and panels, marked busy, with no personal text', () => {
    const { body } = render(ToolSkeleton, { props: {} });
    expect(body).toContain('aria-busy="true"');
    expect(body).toContain('data-testid="tool-skeleton"');
    expect(body).toContain('ui-skeleton title');
    expect(body.match(/ui-skeleton block/g)?.length).toBe(3);
    expect(body).toContain('Loading your account…');
  });

  it('draws the admin rail with placeholder rows until the account is known', () => {
    const { body } = render(AdminShell, { props: { groups: [], loading: true, children: child } });
    expect(body).toContain('Admin sections');
    expect(body).toContain('data-testid="rail-skeleton"');
    expect(body.match(/<span class="row[^"]* sk[^"]*">/g)?.length).toBe(8);
    expect(body).not.toContain('Your profile');
    expect(body).not.toContain('Staff');
    expect(body).toContain('<p>page</p>');
  });
});
