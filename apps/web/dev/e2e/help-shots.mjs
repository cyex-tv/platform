// What help-pictures.mjs takes: name -> the page, the steps before it (`click` / `type` in an element,
// named as in find()), and the part to show (`frame`, up to `max` px tall). Each name stands in
// src/lib/help/pictures.ts with its article.
const ME = '/users/94297852309677720';
const SET = '/sets/01JD8XSET0000000000000MAIN';
const EMOTE = '/emotes/01JD8X00000000000000000009';
const sec = (title) => ['section.sec', title];

export const SHOTS = {
  'sign-in': { path: '/signin', signedOut: true, height: 580, width: 820 },
  'add-to-set': { path: '/emotes', height: 760, width: 1240 },
  'active-set': { path: '/me/settings/dashboard', frame: sec('Active sets') },
  'channel-settings': { path: '/me/settings/dashboard', steps: [{ click: ['button', 'Channel settings'] }], dialog: true },
  schedules: { path: '/me/settings/dashboard', steps: [{ click: ['button', 'Schedules'] }, { click: ['dialog button', 'Add schedule'], wait: 900 }], dialog: true, frame: '.sched-dialog[open]' },
  upload: { path: `${ME}/uploads`, steps: [{ click: ['header button', 'Upload'], wait: 1200 }, { in: 'dialog[open] input[type=file]', file: 'https://cdn.cyex.tv/emotes/9cd0628fabc4e1210deaae006355d6ad021b4a6b8b6805b7c7d73cb35665d17c/4x.webp', name: 'PsyCatNod.webp', wait: 1500 }], dialog: true },
  import: { path: `${ME}/uploads`, steps: [{ click: ['main button', 'Import from other platforms'], wait: 900 }, { click: ['dialog button', 'Look for my emotes'], wait: 2500 }], dialog: true },
  'pending-emotes': { path: `${ME}/uploads`, frame: ['.ip-main', 'Uploaded emotes'], max: 456 },
  standing: { path: `${ME}/standing`, frame: ['.standing', 'points'], max: 506 },
  sets: { path: `${ME}/sets`, frame: ['.ip-main', 'Emote sets'], max: 560 },
  'rename-in-set': { path: SET, steps: [{ click: ['.ip-main button', 'Names of '], wait: 900 }], dialog: true },
  themes: { path: SET, width: 1400, steps: [{ click: ['.ip-main .seg *', 'Themes'], wait: 1500 }, { click: ['.look', 'Christmas'], wait: 1200 }], frame: ['.ip-main', 'Themes'], max: 720 },
  'set-history': { path: SET, width: 1400, steps: [{ click: ['.ip-main .seg *', 'Activity'], wait: 1500 }], frame: ['.ip-main section', 'Snapshots'] },
  'check-names': { path: SET, width: 1400, steps: [{ click: ['button', 'Check names'], wait: 900 }], frame: ['section.pb', 'Name clashes'] },
  editors: { path: '/me/settings/editors', frame: sec('Your editors') },
  'editor-permissions': { path: '/me/settings/editors', steps: [{ click: ['main button', 'Edit '], wait: 900 }], dialog: true },
  'editing-for': { path: '/me/settings/editors', frame: sec('Editing for') },
  'name-font': { path: '/me/cosmetics', frame: ['section.panel', 'Name font'] },
  badge: { path: '/me/cosmetics', frame: ['section.panel', 'Badge'] },
  redeem: { path: '/redeem', steps: [{ in: 'form.ticket input', type: 'K7QX9MPA' }], frame: 'form.ticket' },
  'manage-subscription': { path: '/me/settings/billing', steps: [{ eval: "document.querySelector('ul.rows').style.visibility = 'hidden'" }], frame: sec('Renews') },
  'profile-picture': { path: '/me/settings/picture', frame: ['.ip-main', 'Profile picture'], max: 440 },
  connections: { path: '/me/settings/account', frame: sec('Connections') },
  'sign-out': { path: '/me/settings/account', frame: sec('Sign out everywhere') },
  'delete-account': { path: '/me/settings/account', frame: sec('Delete account') },
  'hide-emote': { path: EMOTE, steps: [{ click: ['.head-actions button', 'More'] }], frame: 'section.right', left: 80, tall: 470 },
  notifications: { path: '/me/settings/notifications', frame: ['.ip-main', 'Notifications'], max: 596 },
  'pause-animations': { path: '/me/settings/appearance', frame: sec('Pause animated') },
  'report-bug': { path: '/emotes', steps: [{ click: ['header button', 'Report a bug'], wait: 900 }, { in: 'dialog[open] input', type: 'The filter in my set finds nothing' }], dialog: true },
  'report-emote': { path: EMOTE, steps: [{ click: ['.head-actions button', 'More'] }, { click: ['main button', 'Report'], wait: 900 }], frame: 'section.right', left: 80, tall: 500 },
};
