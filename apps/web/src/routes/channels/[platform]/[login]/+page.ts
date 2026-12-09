import { error, redirect } from '@sveltejs/kit';
import { ApiError } from '$lib/api';
import { gqlRead } from '$lib/gql-read';
import type { Platform } from '$lib/gql/graphql';
import { CHANNEL } from '$lib/queries';
import { activeHref } from '$lib/profile/active';
import type { PageLoad } from './$types';

const PLATFORMS: Record<string, Platform> = { twitch: 'TWITCH', kick: 'KICK' };

export const load: PageLoad = async ({ fetch, params, url }) => {
  const platform = PLATFORMS[params.platform.toLowerCase()];
  if (!platform) error(404, 'cyex.tv only supports Twitch and Kick channels.');
  // Logins are case-insensitive: one address per channel.
  const key = params.platform.toLowerCase();
  const login = params.login.toLowerCase();
  if (key !== params.platform || login !== params.login) {
    redirect(308, `/channels/${key}/${encodeURIComponent(login)}${url.search}`);
  }
  // The channel's page is its account's Active emotes tab now (owner rule 2026/12/02): old links
  // and bookmarks land there, on this channel.
  let to: string;
  try {
    const { channelByLogin } = await gqlRead(CHANNEL, { platform, login: params.login }, fetch);
    if (!channelByLogin) error(404, `${params.login} isn’t on cyex.tv yet.`);
    to = activeHref(channelByLogin.account.id, channelByLogin.platform);
  } catch (e) {
    if (e instanceof ApiError) error(503, e.message);
    throw e;
  }
  redirect(308, to);
};
