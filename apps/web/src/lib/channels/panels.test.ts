import { describe, expect, it } from 'vitest';
import type { MyChannelsQuery } from '$lib/gql/graphql';
import { canActivate, canEditSchedules, canManage, channelPanelHref, channelsRedirect, eligibleChannels, panelFromUrl, pickChannel } from './panels';

const ch = (platform: string, id: string, owner: string) =>
  ({ platform, platformChannelId: id, login: id, activeSetId: null, separateSets: false, allowPersonalEmotes: true, modifiers: 'ALL', account: { id: owner, displayName: owner.toLowerCase() } }) as MyChannelsQuery['myChannels'][number];
const set = (id: string, owner: string, kind = 'CHANNEL') => ({ id, name: id, kind, owner: { id: owner } }) as MyChannelsQuery['mySets'][number];
const data = {
  myChannels: [ch('TWITCH', 't1', 'ME'), ch('KICK', 'k1', 'ME')],
  mySets: [set('mine', 'ME'), set('personal', 'ME', 'PERSONAL')],
  editorChannels: [ch('TWITCH', 'a1', 'ANA'), ch('TWITCH', 'b1', 'BOB')],
  editorSets: [set('anas', 'ANA')],
  editorOf: [{ account: { id: 'ANA' }, permissions: ['CHANNELS', 'SETS'] }, { account: { id: 'BOB' }, permissions: ['PROFILE'] }],
} as unknown as MyChannelsQuery;

describe('the channels a pop-up lists', () => {
  it('are yours, then those of accounts you edit with its permission', () => {
    const list = eligibleChannels(data, 'settings', 'ME');
    expect(list.map((e) => e.channel.platformChannelId)).toEqual(['t1', 'k1', 'a1']);
    expect(list[0]).toMatchObject({ owner: null, permissions: null, sets: [{ id: 'mine', name: 'mine' }] });
    expect(list[2]).toMatchObject({ owner: 'ana', sets: [{ id: 'anas', name: 'anas' }] });
  });
  it('leave out an account whose grant doesn’t reach what the pop-up changes', () => {
    // Schedules lists every grant that reaches the channels (reading); only Set schedules edits them.
    expect(canManage(['CHANNELS'], 'schedules')).toBe(true);
    expect(canManage(['SETS'], 'schedules')).toBe(true);
    expect(canManage(['SCHEDULES'], 'schedules')).toBe(true);
    expect(canManage(['PROFILE'], 'schedules')).toBe(false);
    expect(canEditSchedules(['CHANNELS', 'SETS'])).toBe(false);
    expect(canEditSchedules(['SCHEDULES'])).toBe(true);
    expect(canEditSchedules(null)).toBe(true);
    // Sets alone still picks the active set, which Channel settings shows.
    expect(canManage(['SETS'], 'settings')).toBe(true);
    expect(canManage(['SCHEDULES'], 'settings')).toBe(false);
    expect(canManage(['PROFILE'], 'settings')).toBe(false);
    expect(eligibleChannels(data, 'schedules', 'ME').map((e) => e.channel.platformChannelId)).toEqual(['t1', 'k1', 'a1']);
    const scheduler = { ...data, editorOf: [{ account: { id: 'ANA' }, permissions: ['SCHEDULES'] }] } as unknown as MyChannelsQuery;
    expect(eligibleChannels(scheduler, 'schedules', 'ME').map((e) => e.channel.platformChannelId)).toEqual(['t1', 'k1', 'a1']);
    expect(eligibleChannels(scheduler, 'settings', 'ME').map((e) => e.channel.platformChannelId)).toEqual(['t1', 'k1']);
  });
  it('are none before the data is in', () => {
    expect(eligibleChannels(null, 'settings', 'ME')).toEqual([]);
  });
});

describe('switching a set by hand', () => {
  it('is the owner’s, and an editor’s with the sets permission', () => {
    expect(canActivate(null)).toBe(true);
    expect(canActivate(['SETS'])).toBe(true);
    // Channel settings still picks it, as the API allows (ADR 0014, amendment 2026/12/22).
    expect(canActivate(['CHANNELS'])).toBe(true);
    expect(canActivate(['SCHEDULES'])).toBe(false);
  });
});

describe('pop-up addresses', () => {
  it('open a pop-up on the dashboard, on a channel or an owner', () => {
    expect(channelPanelHref('settings')).toBe('/me/settings/dashboard?panel=settings');
    expect(channelPanelHref('schedules', { channel: 'twitch:1' })).toBe('/me/settings/dashboard?panel=schedules&channel=twitch%3A1');
    expect(channelPanelHref('settings', { owner: 'ANA' })).toBe('/me/settings/dashboard?panel=settings&owner=ANA');
  });
  it('are read back, and anything else opens none', () => {
    expect(panelFromUrl(new URLSearchParams('panel=schedules&channel=kick:k1'))).toEqual({ panel: 'schedules', channel: 'kick:k1', owner: null });
    expect(panelFromUrl(new URLSearchParams('panel=nope'))).toBeNull();
    expect(panelFromUrl(new URLSearchParams(''))).toBeNull();
  });
  it('pick the channel asked for, else the owner’s first, else the first', () => {
    const list = eligibleChannels(data, 'settings', 'ME');
    expect(pickChannel(list, 'kick:k1', null)).toBe('kick:k1');
    expect(pickChannel(list, null, 'ANA')).toBe('twitch:a1');
    expect(pickChannel(list, 'twitch:gone', null)).toBe('twitch:t1');
    expect(pickChannel([], null, null)).toBeNull();
  });
  it('send the old /me/channels to Channel settings, the query kept', () => {
    expect(channelsRedirect(new URLSearchParams(''))).toBe('/me/settings/dashboard?panel=settings');
    expect(channelsRedirect(new URLSearchParams('owner=ANA'))).toBe('/me/settings/dashboard?owner=ANA&panel=settings');
    expect(channelsRedirect(new URLSearchParams('panel=schedules'))).toBe('/me/settings/dashboard?panel=schedules');
  });
});
