// Mock API: imports (ADR 0043). Your own emotes on 7TV, BTTV and FFZ, as the API would map them,
// and import jobs that move a few emotes further each time they are read. MOCK_IMPORT_UNAVAILABLE
// names providers that answer as unreachable (`7tv,ffz`), to see those states. MOCK_IMPORT_MANY=120
// adds that many more made-up 7TV emotes (drawn faces, a few sharing a name), to see a full grid.
import { nameFor, picture, spec } from './art.mjs';
import { HELP } from './config.mjs';
import { ALL } from './emotes.mjs';

const OFF = new Set((process.env.MOCK_IMPORT_UNAVAILABLE ?? '').split(',').map((s) => s.trim().toLowerCase()).filter(Boolean));
export const PROVIDERS = [
  { provider: 'SEVEN_TV', key: '7tv', name: '7TV' },
  { provider: 'BTTV', key: 'bttv', name: 'BTTV' },
  { provider: 'FFZ', key: 'ffz', name: 'FFZ' },
];
export const BTTV_NOTE = "Only the emotes in your own BTTV channel can be found. Emotes you uploaded and only shared into other channels aren't visible to us, because BTTV doesn't offer a public way to list them.";
const WIDE = "Personal emotes can't be wider than 3:1.";
const WIDE_NOTE = "Wider than 3:1, so it can't be a personal emote here. It can still go in channel sets.";

const stv = (id) => ({ preview: `https://cdn.7tv.app/emote/${id}/2x.webp` });
const e = (o) => ({
  tags: [], animated: false, width: 128, height: 128, personalReason: null, private: false, zeroWidth: false, notes: [],
  alreadyImported: false, emoteId: null, checked: true, ...o,
});

// What each provider would offer, mapped as the API maps it. Two 7TV emotes came in before.
export const OFFER = {
  SEVEN_TV: [
    e({ externalId: '01HSTVMOCK0000000000000001', name: 'pepeJAM', tags: ['pepe', 'dance'], animated: true, originListing: 'Listed publicly on 7TV', originPersonal: 'Approved for personal use on 7TV', publicListing: 'APPROVED', personalUse: 'APPROVED', previewUrl: stv('01HSTVMOCK0000000000000001').preview }),
    e({ externalId: '01HSTVMOCK0000000000000002', name: 'catNod', originListing: 'Listed publicly on 7TV', originPersonal: 'Not approved for personal use on 7TV', publicListing: 'APPROVED', personalUse: 'PENDING', previewUrl: stv('01HSTVMOCK0000000000000002').preview }),
    e({ externalId: '01HSTVMOCK0000000000000003', name: 'longCatWide', width: 512, height: 128, originListing: 'Listed publicly on 7TV', originPersonal: 'Approved for personal use on 7TV', publicListing: 'APPROVED', personalUse: 'DENIED', personalReason: WIDE, notes: [WIDE_NOTE], previewUrl: stv('01HSTVMOCK0000000000000003').preview }),
    e({ externalId: '01HSTVMOCK0000000000000004', name: 'myDraft', originListing: 'Private on 7TV', originPersonal: 'Not approved for personal use on 7TV', publicListing: 'PENDING', personalUse: 'PENDING', private: true, notes: ['Private on 7TV. It comes in private, so only you can use it until you change that.'], previewUrl: stv('01HSTVMOCK0000000000000004').preview }),
    e({ externalId: '01HSTVMOCK0000000000000005', name: 'spicyOne', originListing: 'Listed publicly on 7TV', originPersonal: 'Not approved for personal use on 7TV', publicListing: 'PENDING', personalUse: 'PENDING', notes: ['Marked NSFW on 7TV, so a moderator reviews its public listing here first.'], previewUrl: stv('01HSTVMOCK0000000000000005').preview }),
    e({ externalId: '01HSTVMOCK0000000000000006', name: 'noPersonal', originListing: 'Not listed on 7TV', originPersonal: 'Denied for personal use on 7TV', publicListing: 'PENDING', personalUse: 'DENIED', personalReason: 'Denied for personal use on 7TV.', previewUrl: stv('01HSTVMOCK0000000000000006').preview }),
    e({ externalId: '01HSTVMOCK0000000000000007', name: 'overlayHat', zeroWidth: true, originListing: 'Listed publicly on 7TV', originPersonal: 'Approved for personal use on 7TV', publicListing: 'APPROVED', personalUse: 'APPROVED', previewUrl: stv('01HSTVMOCK0000000000000007').preview }),
    e({ externalId: '01HSTVMOCK0000000000000008', name: 'oldFriend', originListing: 'Listed publicly on 7TV', originPersonal: 'Approved for personal use on 7TV', publicListing: 'APPROVED', personalUse: 'APPROVED', alreadyImported: true, emoteId: '01JD8X00000000000000EMOTE1', checked: false, previewUrl: stv('01HSTVMOCK0000000000000008').preview }),
    e({ externalId: '01HSTVMOCK0000000000000009', name: 'oldFriend2', animated: true, originListing: 'Listed publicly on 7TV', originPersonal: 'Not approved for personal use on 7TV', publicListing: 'APPROVED', personalUse: 'PENDING', alreadyImported: true, emoteId: '01JD8X00000000000000EMOTE2', checked: false, previewUrl: stv('01HSTVMOCK0000000000000009').preview }),
  ],
  BTTV: [
    e({ externalId: '5f1b0186cf6d2144653d2970', name: 'catJAM', animated: true, width: null, height: null, originListing: 'In your BTTV channel emotes', originPersonal: 'BTTV has no personal-use approval', publicListing: 'APPROVED', personalUse: 'PENDING', previewUrl: 'https://cdn.betterttv.net/emote/5f1b0186cf6d2144653d2970/3x' }),
    e({ externalId: '5f1b0186cf6d2144653d2971', name: 'monkaHmm', width: 112, height: 112, originListing: 'In your BTTV channel emotes', originPersonal: 'BTTV has no personal-use approval', publicListing: 'APPROVED', personalUse: 'PENDING', previewUrl: 'https://cdn.betterttv.net/emote/5f1b0186cf6d2144653d2971/3x.png' }),
  ],
  FFZ: [
    e({ externalId: '381875', name: 'KEKWait', width: 32, height: 32, originListing: 'Public on FFZ', originPersonal: 'FFZ has no personal-use approval', publicListing: 'APPROVED', personalUse: 'PENDING', previewUrl: 'https://cdn.frankerfacez.com/emote/381875/4' }),
    e({ externalId: '381876', name: 'secretFFZ', width: 32, height: 32, originListing: 'Private on FFZ', originPersonal: 'FFZ has no personal-use approval', publicListing: 'PENDING', personalUse: 'PENDING', private: true, notes: ['Private on FFZ. It comes in private, so only you can use it until you change that.'], previewUrl: 'https://cdn.frankerfacez.com/emote/381876/4' }),
    e({ externalId: '381877', name: 'notYetFFZ', width: 32, height: 32, originListing: 'Waiting for approval on FFZ', originPersonal: 'FFZ has no personal-use approval', publicListing: 'PENDING', personalUse: 'PENDING', notes: ['Still waiting for approval on FFZ, so a moderator reviews its public listing here.'], previewUrl: 'https://cdn.frankerfacez.com/emote/381877/4' }),
    e({ externalId: '381878', name: 'rainbowMod', width: 32, height: 32, originListing: 'Public on FFZ', originPersonal: 'FFZ has no personal-use approval', publicListing: 'APPROVED', personalUse: 'PENDING', notes: ['An FFZ effect modifier. cyex.tv has no such effects, so it comes in as a plain emote.'], previewUrl: 'https://cdn.frankerfacez.com/emote/381878/4' }),
    // Animated on FFZ: its preview is the moving picture (animated/2), as the API sends it.
    e({ externalId: '774432', name: 'zonianShy', animated: true, width: 32, height: 32, originListing: 'Public on FFZ', originPersonal: 'FFZ has no personal-use approval', publicListing: 'APPROVED', personalUse: 'PENDING', previewUrl: 'https://cdn.frankerfacez.com/emote/774432/animated/2' }),
    e({ externalId: '381879', name: 'wideBanner', width: 128, height: 32, originListing: 'Public on FFZ', originPersonal: 'FFZ has no personal-use approval', publicListing: 'APPROVED', personalUse: 'DENIED', personalReason: WIDE, notes: [WIDE_NOTE], previewUrl: 'https://cdn.frankerfacez.com/emote/381879/4' }),
  ],
};

// MOCK_HELP=1: real emotes to bring over.
if (HELP) Object.values(OFFER).flat().forEach((o, i) => Object.assign(o, { name: ALL[i + 20].name, animated: ALL[i + 20].animated, width: 128, height: 128, previewUrl: `${ALL[i + 20].host}/2x.webp` }));

// The larger set (MOCK_IMPORT_MANY): every 9th one is private, some are wide, a few repeat a name
// another platform has too, so the name clash filter has something to find.
const MANY = Math.min(900, Math.max(0, Number(process.env.MOCK_IMPORT_MANY ?? 0) || 0));
const CLASH = ['catJAM', 'KEKWait', 'pepeJAM'];
for (let i = 0; i < MANY; i++) {
  const s = spec(i + 40);
  const wide = s.wide;
  const priv = i % 9 === 4;
  const name = i % 23 === 5 ? CLASH[(i / 23 | 0) % CLASH.length] : nameFor(i + 40);
  OFFER.SEVEN_TV.push(e({
    externalId: `01HSTVMANY${String(i).padStart(16, '0')}`, name, animated: !!s.animated, width: wide ? 384 : 128, height: 128,
    originListing: priv ? 'Private on 7TV' : 'Listed publicly on 7TV', originPersonal: wide ? 'Not approved for personal use on 7TV' : 'Approved for personal use on 7TV',
    publicListing: priv ? 'PENDING' : 'APPROVED', personalUse: wide ? 'DENIED' : 'APPROVED', personalReason: wide ? WIDE : null, private: priv,
    notes: wide ? [WIDE_NOTE] : priv ? ['Private on 7TV. It comes in private, so only you can use it until you change that.'] : [],
    previewUrl: `data:image/svg+xml,${encodeURIComponent(picture(i + 40, 4))}`,
  }));
}

export const unavailable = (provider) => OFF.has((PROVIDERS.find((p) => p.provider === provider) ?? {}).key);
export const JOBS = [];
export const state = { promptSeen: false, nextJob: 1, nextEmote: 1 };

// One earlier import that finished, so the progress view has something to show at once.
export const DONE_JOB_ID = '01JDIMPORTJOB0000000000000';
JOBS.push({
  id: DONE_JOB_ID, provider: 'SEVEN_TV', state: 'DONE', total: 3, error: null, createdAt: '2026-11-29T18:00:00.000Z', finishedAt: '2026-11-29T18:00:40.000Z', queue: [],
  items: [
    { externalId: '01HSTVMOCK0000000000000008', name: 'oldFriend', outcome: 'IMPORTED', reason: null, emoteId: '01JD8X00000000000000EMOTE1' },
    { externalId: '01HSTVMOCK0000000000000009', name: 'oldFriend2', outcome: 'IMPORTED', reason: null, emoteId: '01JD8X00000000000000EMOTE2' },
    { externalId: '01HSTVMOCK00000000000000GN', name: 'goneEmote', outcome: 'SKIPPED', reason: "This emote isn't one of yours on 7TV any more.", emoteId: null },
  ],
});
