// oEmbed for link previews (see lib/meta.ts and routes/oembed): the page's author as a clickable
// line above the title in Discord, with cyex.tv as the provider.
import type { MetaAuthor } from './meta';

const NAME_MAX = 100;

/** A link the author line may point at: a profile here, or a channel on Twitch or Kick. */
export function allowedAuthorUrl(raw: string, site: string): boolean {
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return false;
  }
  if (url.username || url.password || url.search || url.hash) return false;
  if (url.origin === new URL(site).origin) return /^\/users\/[^/]+$/.test(url.pathname);
  if (url.protocol !== 'https:') return false;
  return ['www.twitch.tv', 'kick.com'].includes(url.hostname) && /^\/[A-Za-z0-9_]+$/.test(url.pathname);
}

/** Where <Meta> points crawlers for the author line. */
export function oembedHref(site: string, author: MetaAuthor): string {
  return `${site}/oembed?${new URLSearchParams({ author: author.name, author_url: author.url })}`;
}

/** The oEmbed document for `/oembed?author=…&author_url=…`; the author only when its link is allowed. */
export function oembedBody(params: URLSearchParams, site: string): Record<string, string> {
  const name = (params.get('author') ?? '').trim().slice(0, NAME_MAX);
  const link = params.get('author_url') ?? '';
  const body: Record<string, string> = { version: '1.0', type: 'link', provider_name: 'cyex.tv', provider_url: `${site}/` };
  if (name && allowedAuthorUrl(link, site)) Object.assign(body, { author_name: name, author_url: link });
  return body;
}
