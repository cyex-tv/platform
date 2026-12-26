import { error } from '@sveltejs/kit';
import { article } from '$lib/help/articles';
import type { PageLoad } from './$types';

// Rendered when asked for, not at build time: a prerendered page needs its own Cloudflare rule
// (prerender-doc.test.ts), and there is one page per article.
export const load: PageLoad = ({ params }) => {
  if (!article(params.id)) error(404, 'There’s no help article here.');
  return { id: params.id, footer: 'slim' as const, skipTo: 'help-article' };
};
